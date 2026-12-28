import { useState, useEffect } from "react";
import { Icon } from "@iconify/react";
import type { ModLoader } from "../../../types/profile";
import { Modal } from "../../ui/Modal";
import { Button } from "../../ui/buttons/Button";
import { StatusMessage } from "../../ui/StatusMessage";
import { useThemeStore } from "../../../store/useThemeStore";
import { SearchStyleInput } from "../../ui/Input";
import { RangeSlider } from "../../ui/RangeSlider";
import { Checkbox } from "../../ui/Checkbox";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { useGlobalModal } from "../../../hooks/useGlobalModal";
import { IconPicker, type ChosenIcon } from "../IconPicker";
import { handleIconImgLoad } from "../../../lib/texture-image";
import { getRandomBlockIcon } from "../../../data/block-icons";
import { getDefaultMemoryMaxMb, getSystemRamMb } from "../../../services/profile-service";
import { logError } from "../../../utils/logging-utils";
import { finalProfileName } from "../../../lib/profile-name";
import { loaderLabel } from "../../../lib/loader-icons";
import { parseErrorMessage } from "../../../utils/error-utils";

const forbiddenChars = /[<>:"/\\|?*]/g;

interface ProfileWizardV2Step3Props {
    onClose: () => void;
    onBack: () => void;
    onCreate: (profileData: {
        name: string;
        group: string | null;
        minecraftVersion: string;
        loader: ModLoader;
        loaderVersion: string | null;
        memoryMaxMb: number;
        selectedNoriskPackId: string | null;
        use_shared_minecraft_folder?: boolean;
        chosenIcon: ChosenIcon;
    }) => void;
    selectedMinecraftVersion: string;
    selectedLoader: ModLoader;
    selectedLoaderVersion: string | null;
    selectedNoriskPackId: string | null;
    defaultGroup?: string | null;
}

const FALLBACK_MEMORY_MB = 4096;

interface MemoryDefaults {
    systemMb: number;
    recommendedMb: number;
}

let cachedMemoryDefaults: MemoryDefaults | null = null;

export async function loadMemoryDefaults(): Promise<MemoryDefaults> {
    if (cachedMemoryDefaults) return cachedMemoryDefaults;
    try {
        const [systemMb, recommendedMb] = await Promise.all([getSystemRamMb(), getDefaultMemoryMaxMb()]);
        cachedMemoryDefaults = { systemMb, recommendedMb };
        return cachedMemoryDefaults;
    } catch (e) {
        logError(`[ProfileWizard] Failed to load memory defaults: ${e}`);
        return { systemMb: 16384, recommendedMb: FALLBACK_MEMORY_MB };
    }
}

export function ProfileWizardV2Step3({
    onClose,
    onBack,
    onCreate,
    selectedMinecraftVersion,
    selectedLoader,
    selectedLoaderVersion,
    selectedNoriskPackId,
    defaultGroup
}: ProfileWizardV2Step3Props) {
    const { t } = useTranslation();
    const accentColor = useThemeStore((state) => state.accentColor);
    const { showModal, hideModal } = useGlobalModal();
    const [chosenIcon, setChosenIcon] = useState<ChosenIcon>(() => ({ url: getRandomBlockIcon().url }));
    const [profileName, setProfileName] = useState("");
    const [profileGroup, setProfileGroup] = useState(defaultGroup || "");
    const [memoryDefaults, setMemoryDefaults] = useState<MemoryDefaults | null>(cachedMemoryDefaults);
    const [memoryMaxMb, setMemoryMaxMb] = useState<number>(0);
    const [useSharedMinecraftFolder, setUseSharedMinecraftFolder] = useState(
        defaultGroup && defaultGroup.toLowerCase() !== "modpacks"
    ); // Default to true when group exists and is not "modpacks"
    const recommendedRam = memoryDefaults?.recommendedMb ?? FALLBACK_MEMORY_MB;
    const systemRamMb = memoryDefaults?.systemMb ?? FALLBACK_MEMORY_MB;
    const effectiveMemoryMaxMb = memoryMaxMb || recommendedRam;

    useEffect(() => {
        if (memoryDefaults) return;
        let cancelled = false;
        loadMemoryDefaults().then((defaults) => {
            if (!cancelled) setMemoryDefaults(defaults);
        });
        return () => {
            cancelled = true;
        };
    }, [memoryDefaults]);

    // Update profile group when defaultGroup changes
    useEffect(() => {
        if (defaultGroup && !profileGroup) {
            setProfileGroup(defaultGroup);
        }
    }, [defaultGroup]);

    // Update shared Minecraft folder setting when defaultGroup changes
    useEffect(() => {
        setUseSharedMinecraftFolder(
            defaultGroup && defaultGroup.toLowerCase() !== "modpacks"
        );
    }, [defaultGroup]);

    const [creating, setCreating] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const handleMemoryChange = (value: number) => {
        setMemoryMaxMb(value);
    };


    // Auto-generate profile name based on loader and minecraft version
    useEffect(() => {
        const generateProfileName = () => {
            const loaderName = loaderLabel(selectedLoader);
            return `${loaderName} ${selectedMinecraftVersion}`;
        };

        setProfileName(generateProfileName());
    }, [selectedLoader, selectedMinecraftVersion]);

    const openIconPicker = () => {
        showModal("profile-icon-picker", (
            <IconPicker
                selected={chosenIcon}
                onSelect={setChosenIcon}
                onClose={() => hideModal("profile-icon-picker")}
            />
        ), 1100);
    };

    const handleCreate = async () => {
        const name = finalProfileName(profileName);
        if (!name) {
            setError(t('profiles.wizard.nameRequired'));
            return;
        }

        setCreating(true);
        setError(null);

        try {
            await onCreate({
                name,
                group: profileGroup.trim() || null,
                minecraftVersion: selectedMinecraftVersion,
                loader: selectedLoader,
                loaderVersion: selectedLoaderVersion,
                memoryMaxMb: effectiveMemoryMaxMb,
                selectedNoriskPackId: selectedNoriskPackId,
                use_shared_minecraft_folder: useSharedMinecraftFolder,
                chosenIcon: chosenIcon
            });
        } catch (err) {
            console.error("Failed to create profile:", err);
            setError(t('profiles.wizard.createError', { error: parseErrorMessage(err) }));
        } finally {
            setCreating(false);
        }
    };

    const [profileCharRemoved, setProfileCharRemoved] = useState(false);

    const handleProfileNameChange = (e: React.ChangeEvent<HTMLInputElement>) => {
        const value = e.target.value;
        const cleanValue = value.replace(forbiddenChars, "");

        setProfileCharRemoved(value !== cleanValue);

        setProfileName(cleanValue);
    };

    const renderContent = () => {
        if (error) {
            return <StatusMessage type="error" message={error} />;
        }

        const iconPreviewSrc = "url" in chosenIcon ? chosenIcon.url : convertFileSrc(chosenIcon.path);

        return (
            <div className="space-y-8">
                <div className="flex gap-4 items-end">
                    <button
                        type="button"
                        onClick={openIconPicker}
                        title={t('profiles.wizard.profileIcon')}
                        className="w-[52px] h-[52px] flex-shrink-0 rounded-lg border-2 overflow-hidden flex items-center justify-center bg-black/30 hover:scale-105 transition-transform"
                        style={{ borderColor: `${accentColor.value}80` }}
                    >
                        <img
                            src={iconPreviewSrc}
                            alt=""
                            className="w-full h-full object-cover"
                            onLoad={handleIconImgLoad}
                        />
                    </button>
                    <div className="grid grid-cols-2 gap-4 flex-1">
                    <div className="space-y-2">
                        <label className="block text-base font-minecraft text-white/50">
                            {t('profiles.wizard.profileName')}
                        </label>
                        <div className="relative">
                            <SearchStyleInput
                                value={profileName}
                                onChange={handleProfileNameChange}
                                placeholder={t('profiles.wizard.enterProfileName')}
                                required
                            />
                            <div className="absolute left-0 top-full mt-1 space-y-0.5">
                                {profileCharRemoved && (
                                    <p className="text-xs text-red-400 font-minecraft">
                                        {t('profiles.wizard.forbiddenChars')}
                                    </p>
                                )}
                            </div>
                        </div>
                    </div>

                    <div className="space-y-2">
                        <label className="block text-base font-minecraft text-white/50">
                            {t('profiles.wizard.groupOptional')}
                        </label>
                        <SearchStyleInput
                            value={profileGroup}
                            onChange={(e) => setProfileGroup(e.target.value)}
                            placeholder={t('profiles.wizard.enterGroupName')}
                        />
                    </div>
                    </div>
                </div>

                {/* Checkbox Options */}
                <div className="grid grid-cols-1 gap-3">
                    <div className="space-y-1">
                        <Checkbox
                            label={t('profiles.wizard.useSharedFolder')}
                            checked={useSharedMinecraftFolder}
                            onChange={(event) => setUseSharedMinecraftFolder(event.target.checked)}
                            description={t('profiles.wizard.sharedFolderDescription')}
                            descriptionClassName="font-minecraft text-sm"
                            size="lg"
                        />
                        <p className="text-xs text-white/50 font-minecraft ml-10 -mt-1">
                            {t('profiles.wizard.canChangeAnytime')}
                        </p>
                    </div>
                </div>

                {/* RAM Settings */}
                <div className={`space-y-3 ${memoryDefaults ? "" : "invisible"}`}>
                    <label className="block text-base font-minecraft text-white/50">
                        {t('profiles.wizard.recommendedRam', { ram: recommendedRam })}
                    </label>
                    <RangeSlider
                        value={effectiveMemoryMaxMb}
                        onChange={handleMemoryChange}
                        min={1024}
                        max={systemRamMb}
                        step={512}
                        valueLabel={`${effectiveMemoryMaxMb} MB (${(effectiveMemoryMaxMb / 1024).toFixed(1)} GB)`}
                        minLabel="1 GB"
                        maxLabel={`${systemRamMb} MB`}
                        variant="flat"
                        recommendedRange={[4096, 8192]}
                        unit="MB"
                    />
                </div>

            </div>
        );
    };

    const renderFooter = () => (
        <div className="flex justify-between items-center">
            <Button
                variant="secondary"
                onClick={onBack}
                disabled={creating}
                size="md"
                className="text-sm"
                icon={<Icon icon="solar:arrow-left-bold" className="w-5 h-5" />}
                iconPosition="left"
            >
                {t('profiles.wizard.back')}
            </Button>

            <Button
                variant="success"
                onClick={handleCreate}
                disabled={
                    creating ||
                    !finalProfileName(profileName)
                }
                size="md"
                className="min-w-[180px] text-sm"
                icon={
                    creating ? (
                        <Icon icon="svg-spinners:ring-resize" className="w-5 h-5" />
                    ) : (
                        <Icon icon="solar:check-circle-bold" className="w-5 h-5" />
                    )
                }
                iconPosition="left"
            >
                {creating ? t('profiles.wizard.creating') : t('profiles.wizard.createProfile')}
            </Button>
        </div>
    );

    return (
        <Modal
            title={t('profiles.wizard.detailsTitle')}
            onClose={onClose}
            width="lg"
            footer={renderFooter()}
        >
            <div className="min-h-[500px] p-6 overflow-hidden flex flex-col justify-center">
                {renderContent()}
            </div>
        </Modal>
    );
}