import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useGlobalModalStore } from "../../hooks/useGlobalModal";
import { SupportRequestService } from "../../services/support-request-service";
import { DataStep } from "./DataStep";
import { DoneStep } from "./DoneStep";
import { ErrorStep } from "./ErrorStep";
import { FixStep } from "./FixStep";
import { HelloStep } from "./HelloStep";
import { Spinner, SupportFrame, type StepFlow } from "./parts";
import { ProfileStep } from "./ProfileStep";
import { ShareProfileStep } from "./ShareProfileStep";
import { getSupportItemDefinition, requestNeedsProfile, type SupportItemGroup } from "./supportItems";
import { usePreparedItems } from "./usePreparedItems";
import { useSupportProfiles } from "./useSupportProfiles";
import { useSupportRequest } from "./useSupportRequest";

const SUPPORT_REQUEST_MODAL_ID = "support-request";

const shownRequest = { code: "", failed: false };

export function openSupportRequestDialog(code: string | undefined) {
  if (typeof code !== "string" || code.trim() === "") return;
  const { modals, openModal, closeModal } = useGlobalModalStore.getState();
  const alreadyOpen = modals.some((modal) => modal.id === SUPPORT_REQUEST_MODAL_ID) && shownRequest.code === code;
  if (alreadyOpen && !shownRequest.failed) return;
  shownRequest.code = code;
  shownRequest.failed = false;
  openModal(
    SUPPORT_REQUEST_MODAL_ID,
    <SupportRequestDialog
      key={`${code}:${Date.now()}`}
      code={code}
      onClose={() => closeModal(SUPPORT_REQUEST_MODAL_ID)}
    />,
  );
}

type Step = "hello" | "profile" | "fix" | "data" | "share" | "done";

const LOADING_DELAY_MS = 300;

function SupportRequestDialog({ code, onClose }: { code: string; onClose: () => void }) {
  const { t } = useTranslation();
  const request = useSupportRequest(code);
  const profiles = useSupportProfiles();
  const [step, setStep] = useState<Step>("hello");
  const [actionCursor, setActionCursor] = useState(0);
  const [sent, setSent] = useState(false);
  const [slow, setSlow] = useState(false);
  const profileNeeded = requestNeedsProfile(request.info?.items ?? []);
  const profileMissing = profileNeeded && !profiles.profile && profiles.ready;
  const items = usePreparedItems({
    code,
    accountId: request.info?.account.id,
    profileId: profiles.profileId,
    profileNeeded,
    active: step !== "hello" && step !== "profile",
    showError: request.showError,
  });

  const close = () => {
    void SupportRequestService.close(code);
    onClose();
  };

  const requested = (group: SupportItemGroup) =>
    !!request.info?.items.some((i) => getSupportItemDefinition(i.type)?.group === group);
  const pickProfile = profiles.sorted.length > 1 && profileNeeded;
  const hasFixStep =
    (!profileNeeded || !!profiles.profileId) && (items.prepared ? items.runnableActions.length > 0 : requested("action"));
  const hasDataStep = items.prepared ? items.dataItems.length > 0 : requested("data");
  const lastStep: Step = requested("share") ? "share" : hasDataStep ? "data" : "done";
  const steps: Step[] = [
    "hello",
    ...(pickProfile ? ["profile" as const] : []),
    ...(hasFixStep ? ["fix" as const] : []),
    ...(lastStep === "done" ? [] : [lastStep]),
  ];
  const lastAction = Math.max(0, items.runnableActions.length - 1);

  useEffect(() => {
    shownRequest.failed = !!request.error;
  }, [request.error]);

  useEffect(() => {
    const timer = window.setTimeout(() => setSlow(true), LOADING_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, []);

  useEffect(() => {
    if (step === "fix" && items.prepared && !items.preparing && items.runnableActions.length === 0) setStep(lastStep);
  }, [step, items.prepared, items.preparing, items.runnableActions.length, lastStep]);

  useEffect(() => {
    if (step === "data" && items.prepared && !items.preparing && items.dataItems.length === 0) setStep("done");
  }, [step, items.prepared, items.preparing, items.dataItems.length]);

  const goToFix = (cursor: number) => {
    setActionCursor(cursor);
    setStep("fix");
  };
  const afterProfile = () => (hasFixStep ? goToFix(0) : setStep(lastStep));
  const beforeFix = () => setStep(pickProfile ? "profile" : "hello");
  const beforeLast = () => (hasFixStep ? goToFix(lastAction) : beforeFix());
  const onSent = () => {
    setSent(true);
    setStep("done");
  };

  if (request.error) {
    return (
      <ErrorStep
        error={request.error}
        close={close}
        reload={() => openSupportRequestDialog(code)}
        dismiss={() => request.setError(null)}
        tryOtherAccounts={request.tryOtherAccounts}
      />
    );
  }

  if (!request.info) {
    if (!slow) return null;
    return (
      <SupportFrame onClose={close}>
        <Spinner text={t("support_request.loading")} />
      </SupportFrame>
    );
  }

  const flow = (next: () => void, back: () => void): StepFlow => ({
    code,
    info: request.info!,
    stepper: { count: steps.length, current: steps.indexOf(step) },
    close,
    next,
    back,
    showError: request.showError,
  });

  switch (step) {
    case "hello":
      return (
        <HelloStep
          flow={flow(() => (pickProfile ? setStep("profile") : afterProfile()), () => {})}
          profilesReady={profiles.ready}
        />
      );
    case "profile":
      return (
        <ProfileStep
          flow={flow(afterProfile, () => setStep("hello"))}
          profiles={profiles}
          locked={items.actionsTouched}
        />
      );
    case "fix":
      return (
        <FixStep
          flow={flow(
            () => (actionCursor < lastAction ? setActionCursor((c) => c + 1) : setStep(lastStep)),
            () => (actionCursor > 0 ? setActionCursor((c) => c - 1) : beforeFix()),
          )}
          items={items}
          cursor={actionCursor}
          profile={profiles.profile}
        />
      );
    case "data":
      return (
        <DataStep
          flow={flow(() => {}, beforeLast)}
          items={items}
          profile={profiles.profile}
          profileMissing={profileMissing}
          onSent={onSent}
        />
      );
    case "share":
      return (
        <ShareProfileStep
          flow={flow(() => {}, beforeLast)}
          items={items}
          profile={profiles.profile}
          profileMissing={profileMissing}
          onSent={onSent}
        />
      );
    case "done":
      return (
        <DoneStep
          flow={{ ...flow(() => {}, beforeLast), stepper: { count: steps.length, current: steps.length } }}
          items={items}
          sent={sent}
          profileMissing={profileMissing}
        />
      );
  }
}
