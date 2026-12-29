import type React from "react";
import { useEffect, useState, useRef } from "react";
import { createPortal } from "react-dom";
import { Icon } from "@iconify/react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/ui/Modal";
import { Button } from "../components/ui/buttons/Button";
import { SearchStyleInput } from "../components/ui/Input";
import { StatusMessage } from "../components/ui/StatusMessage";

interface ConfirmOptions {
  title: string;
  message?: string;
  confirmText?: string;
  cancelText?: string;
  inputLabel?: string;
  inputPlaceholder?: string;
  inputInitialValue?: string;
  inputRequired?: boolean;
  requireTypedText?: string;
  type?: "confirm" | "input" | "warning" | "danger";
  icon?: string;
  fullscreen?: boolean;
  zIndex?: number;
}

export function useConfirmDialog() {
  const { t } = useTranslation();
  const [isOpen, setIsOpen] = useState(false);
  const [isMounted, setIsMounted] = useState(false);
  const [options, setOptions] = useState<ConfirmOptions>({
    title: t("common.confirm"),
    fullscreen: true,
  });
  const [inputValue, setInputValue] = useState("");
  const [isValid, setIsValid] = useState(true);
  const pending = useRef<((value: string | boolean) => void) | null>(null);
  const confirmButtonRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    setIsMounted(true);
    return () => setIsMounted(false);
  }, []);

  const showsInput = options.type === "input" || options.requireTypedText !== undefined;

  const validate = (value: string, opts: ConfirmOptions) =>
    opts.requireTypedText !== undefined
      ? value.trim().toLowerCase() === opts.requireTypedText.trim().toLowerCase()
      : !opts.inputRequired || !!value.trim();

  const confirm = (options: ConfirmOptions): Promise<string | boolean> => {
    return new Promise((resolve) => {
      setOptions({ ...options, fullscreen: options.fullscreen ?? true });
      setInputValue(options.inputInitialValue || "");
      setIsValid(validate(options.inputInitialValue || "", options));
      settle(false);
      pending.current = resolve;
      setIsOpen(true);
    });
  };

  const settle = (value: string | boolean) => {
    const resolve = pending.current;
    pending.current = null;
    resolve?.(value);
  };

  const handleClose = (e?: React.MouseEvent) => {
    if (e) {
      e.stopPropagation();
    }

    setIsOpen(false);
    settle(false);
  };

  const handleConfirm = (e?: React.MouseEvent) => {
    if (e) {
      e.stopPropagation();
    }

    setIsOpen(false);
    settle(options.type === "input" ? inputValue : true);
  };

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const value = e.target.value;
    setInputValue(value);
    setIsValid(validate(value, options));
  };

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (!isOpen) return;

      if (e.key === "Enter" && isValid) {
        e.preventDefault();
        handleConfirm();
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [isOpen, isValid]);

  useEffect(() => {
    if (isOpen && confirmButtonRef.current) {
      confirmButtonRef.current.focus();
    }
  }, [isOpen]);

  const renderFooter = () => (
    <div className="flex justify-end gap-3">
      <Button
        variant="secondary"
        onClick={handleClose}
        size="md"
        className="text-base"
      >
        {options.cancelText || t('common.cancel')}
      </Button>
      <Button
        ref={confirmButtonRef}
        variant={options.type === "danger" ? "destructive" : "default"}
        onClick={handleConfirm}
        disabled={showsInput && !isValid}
        size="md"
        className="text-base"
      >
        {options.confirmText || t('common.confirm')}
      </Button>
    </div>
  );

  const getStatusMessageType = () => {
    switch (options.type) {
      case "warning":
        return "warning";
      case "danger":
        return "error";
      default:
        return "info";
    }
  };

  const renderContent = () => (
    <div
      className={showsInput ? "p-6 space-y-6" : "px-6 pt-6"}
      onClick={(e) => e.stopPropagation()}
    >
      {options.message && (
        <StatusMessage
          type={getStatusMessageType()}
          message={options.message}
        />
      )}

      {showsInput && (
        <div>
          {options.inputLabel && (
            <label className="block text-base font-smallcaps text-white mb-2">
              {options.inputLabel}
            </label>
          )}
          <SearchStyleInput
            value={inputValue}
            onChange={handleInputChange}
            placeholder={options.inputPlaceholder}
            error={!isValid && options.requireTypedText === undefined ? t('common.field_required') : undefined}
            autoFocus
            onClick={(e) => e.stopPropagation()}
          />
        </div>
      )}
    </div>
  );
  const confirmDialog =
    isMounted && isOpen
      ? createPortal(
          <div className="relative" style={{ zIndex: options.zIndex }}>
            <Modal
              title={options.title}
              titleIcon={options.icon ? <Icon icon={options.icon} className="w-5 h-5" /> : undefined}
              onClose={handleClose}
              width="md"
              footer={renderFooter()}
            >
              {renderContent()}
            </Modal>
          </div>,
          document.body,
        )
      : null;

  return {
    confirm,
    confirmDialog,
    isOpen,
  };
}
