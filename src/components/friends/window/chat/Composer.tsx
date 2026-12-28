import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ClipboardEvent, type DragEvent, type KeyboardEvent } from "react";
import { Icon } from "@iconify/react";
import { isMobile } from "../../../../lib/platform";
import { useTranslation } from "react-i18next";
import type { ChatMessage } from "../../../../store/chat-store";
import { cn } from "../../../../lib/utils";
import { sameUuid } from "../../../../lib/uuid";
import { useFriendsStore } from "../../../../store/friends-store";
import { messageSummary } from "./last-message";
import { acceptImages, CHAT_IMAGE_TYPES, MAX_CHAT_IMAGES } from "../../../../lib/chat-images";

const COMPOSER_MAX_PX = 140;

interface Attachment {
  file: File;
  preview: string;
}

function attach(file: File): Attachment {
  return { file, preview: URL.createObjectURL(file) };
}

function release(attachments: Attachment[]) {
  attachments.forEach((a) => URL.revokeObjectURL(a.preview));
}

export function Composer({
  friendName,
  disabled,
  imagesEnabled,
  replying,
  editing,
  onTyping,
  onSend,
  onSaveEdit,
  onEditLast,
  onCancelReply,
  onCancelEdit,
}: {
  friendName: string;
  disabled: boolean;
  imagesEnabled: boolean;
  replying: ChatMessage | null;
  editing: ChatMessage | null;
  onTyping: (text: string) => void;
  onSend: (content: string, images: File[]) => void;
  onSaveEdit: (message: ChatMessage, content: string) => Promise<void>;
  onEditLast: () => boolean;
  onCancelReply: () => void;
  onCancelEdit: () => void;
}) {
  const { t } = useTranslation();
  const me = useFriendsStore((s) => s.currentUser?.uuid);
  const [draft, setDraft] = useState("");
  const [editText, setEditText] = useState<string | null>(null);
  const value = editing ? (editText ?? editing.content) : draft;
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [saving, setSaving] = useState(false);
  const ref = useRef<HTMLTextAreaElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const attachmentsRef = useRef(attachments);
  attachmentsRef.current = attachments;

  const fitHeight = useCallback(() => {
    const el = ref.current;
    const field = el?.parentElement;
    if (!el || !field) return;
    field.style.height = `${field.offsetHeight}px`;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, COMPOSER_MAX_PX)}px`;
    field.style.height = "";
  }, []);

  useLayoutEffect(fitHeight, [fitHeight, value]);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let width = el.clientWidth;
    const observer = new ResizeObserver(() => {
      if (el.clientWidth === width) return;
      width = el.clientWidth;
      fitHeight();
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [fitHeight]);

  useEffect(() => {
    if (!disabled && !isMobile) ref.current?.focus();
  }, [disabled, friendName]);

  useEffect(() => () => release(attachmentsRef.current), []);

  const editingId = editing?.id;
  useLayoutEffect(() => setEditText(null), [editingId]);

  useEffect(() => {
    const el = ref.current;
    if (!el || (!editingId && !replying?.id)) return;
    el.focus();
    el.setSelectionRange(el.value.length, el.value.length);
  }, [editingId, replying?.id]);

  const canUseImages = imagesEnabled && !editing;
  const filled = !!value.trim() || (editing ? editing.images : attachments).length > 0;
  const canSend = filled && !disabled && !saving;
  const canAttach = canUseImages && !disabled && !saving && attachments.length < MAX_CHAT_IMAGES;

  const addFiles = (files: File[]) => {
    if (!canUseImages || files.length === 0) return;
    const kept = acceptImages(attachments.map((a) => a.file), files);
    setAttachments([...attachments, ...kept.slice(attachments.length).map(attach)]);
  };

  const remove = (attachment: Attachment) => {
    release([attachment]);
    setAttachments((current) => current.filter((a) => a !== attachment));
  };

  const sendDraft = (content: string) => {
    onSend(content, attachments.map((a) => a.file));
    release(attachments);
    setDraft("");
    setAttachments([]);
  };

  const change = (text: string) => {
    if (editing) return setEditText(text);
    setDraft(text);
    onTyping(text);
  };

  const submit = async () => {
    const content = value.trim();
    if (!canSend) return;
    if (editing) {
      setSaving(true);
      await onSaveEdit(editing, content);
      setSaving(false);
    } else {
      sendDraft(content);
    }
    requestAnimationFrame(() => ref.current?.focus());
  };

  const submitLabel = t(editing ? "chat.save_edit" : "chat.send");
  const context = editing
    ? {
        message: editing,
        icon: "solar:pen-bold",
        title: t("chat.editing"),
        cancelLabel: t("chat.cancel_edit"),
        onCancel: onCancelEdit,
      }
    : replying && {
        message: replying,
        icon: "solar:reply-bold",
        title: sameUuid(replying.senderId, me)
          ? t("chat.replying_to_self")
          : t("chat.replying_to", { name: friendName }),
        cancelLabel: t("chat.cancel_reply"),
        onCancel: onCancelReply,
      };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      void submit();
    } else if (e.key === "Escape" && context) {
      e.stopPropagation();
      context.onCancel();
    } else if (e.key === "ArrowUp" && !editing && !value && attachments.length === 0 && onEditLast()) {
      e.preventDefault();
    }
  };

  const onPaste = (e: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = Array.from(e.clipboardData.files);
    if (!canUseImages || files.length === 0) return;
    e.preventDefault();
    addFiles(files);
  };

  const onDragOver = (e: DragEvent<HTMLDivElement>) => {
    if (canUseImages && e.dataTransfer.types.includes("Files")) e.preventDefault();
  };

  const onDrop = (e: DragEvent<HTMLDivElement>) => {
    if (!canUseImages) return;
    e.preventDefault();
    addFiles(Array.from(e.dataTransfer.files));
  };

  return (
    <div className={cn("shrink-0 px-5", isMobile && "pb-2")} onDragOver={onDragOver} onDrop={onDrop}>
      {context && (
        <div className="fw-composer-context">
          <Icon icon={context.icon} className="fw-accent h-4 w-4 shrink-0" />
          <span className="fw-meta shrink-0">{context.title}</span>
          <span className="fw-meta fw-faint min-w-0 flex-1 truncate">{messageSummary(context.message, t)}</span>
          <button
            type="button"
            className="fw-icon-btn h-7 w-7"
            onPointerDown={(event) => event.preventDefault()}
            onClick={context.onCancel}
            aria-label={context.cancelLabel}
          >
            <Icon icon="solar:close-circle-bold" className="h-4 w-4" />
          </button>
        </div>
      )}
      {!editing && attachments.length > 0 && (
        <div className="fw-composer-attachments">
          {attachments.map((attachment) => (
            <span key={attachment.preview} className="fw-composer-attachment">
              <img src={attachment.preview} alt="" />
              <button
                type="button"
                onClick={() => remove(attachment)}
                disabled={saving}
                aria-label={t("chat.remove_image")}
              >
                <Icon icon="solar:close-circle-bold" className="h-3 w-3" />
              </button>
            </span>
          ))}
        </div>
      )}
      <div className="fw-field fw-composer h-auto items-end py-2 pr-2">
        {canUseImages && (
          <>
            <button
              type="button"
              className="fw-icon-btn h-7 w-7"
              onClick={() => fileRef.current?.click()}
              disabled={!canAttach}
              aria-label={t("chat.attach_image")}
            >
              <Icon icon="solar:gallery-add-bold" className="h-4 w-4" />
            </button>
            <input
              ref={fileRef}
              type="file"
              accept={CHAT_IMAGE_TYPES.join(",")}
              multiple
              hidden
              onChange={(e) => {
                addFiles(Array.from(e.target.files ?? []));
                e.target.value = "";
              }}
            />
          </>
        )}
        <textarea
          ref={ref}
          rows={1}
          value={value}
          onChange={(e) => change(e.target.value)}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          placeholder={t("chat.message_placeholder", { name: friendName })}
          disabled={disabled}
          className="fw-scroll resize-none py-1"
          style={{ maxHeight: COMPOSER_MAX_PX }}
        />
        <button
          type="button"
          className="fw-icon-btn h-7 w-7"
          data-active={canSend}
          onPointerDown={(event) => event.preventDefault()}
          onClick={submit}
          disabled={!canSend}
          aria-label={submitLabel}
        >
          {saving ? (
            <Icon icon="svg-spinners:ring-resize" className="h-4 w-4" />
          ) : (
            <Icon icon={editing ? "solar:check-circle-bold" : "solar:plain-bold"} className="h-4 w-4" />
          )}
        </button>
      </div>
    </div>
  );
}
