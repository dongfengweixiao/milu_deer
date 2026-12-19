import { linkedSignal, signal, Text, untracked, View } from "nsh";
import { Icon } from "nsh-icon";
import { X } from "nsh-icon-lucide";
import {
  Button,
  Dialog,
  DialogContent,
  Stepper,
  StepperItem,
} from "nsh-longbridge";
import {
  defaultFilterRule,
  type SyncMode,
} from "../../adapters/syncGateway";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import {
  FilterRulesModal,
  splitBytesToUnit,
  unitMultiplier,
  type FilterRuleDraft,
  type SizeUnit,
} from "./task-wizard/FilterRulesModal";
import { NasFolderPickerModal } from "./task-wizard/NasFolderPickerModal";
import { StepDevice } from "./task-wizard/StepDevice";
import { StepPaths } from "./task-wizard/StepPaths";
import { StepRules } from "./task-wizard/StepRules";

export interface TaskWizardModalProps {
  store: SyncStore;
}

export function TaskWizardModal(props: TaskWizardModalProps) {
  const { store } = props;
  const editing = untracked(() => store.editingTask());
  const skipDeviceStep =
    untracked(() => store.wizardSkipDeviceStep()) || editing !== null;
  const defaultRule = editing ? editing.filterRule : defaultFilterRule();

  const step = signal<1 | 2 | 3>(skipDeviceStep ? 2 : 1);

  const preferredAccId = () =>
    editing
      ? editing.nasAccId
      : store.wizardInitialAccountId() ?? store.accounts()[0]?.id ?? 0;
  const nasAccId = linkedSignal<number>(() => preferredAccId());

  const taskName = signal<string>(editing ? editing.name : "");
  const mode = signal<SyncMode>(editing ? editing.mode : "twoWay");
  const openCloud = signal<boolean>(editing ? editing.openCloud : true);
  const openMirror = signal<boolean>(editing ? editing.openMirror : false);

  const pcPath = signal<string>(editing ? editing.pcPath : "");
  const nasPath = signal<string>(editing ? editing.nasPath : "");

  const lowerInit = splitBytesToUnit(defaultRule.sizeLowerBound, "KB");
  const upperInit = splitBytesToUnit(defaultRule.sizeUpperBound, "GB");

  const ignoreDotfiles = signal<boolean>(defaultRule.ignoreDotfiles);
  const enableIgnoreExt = signal<boolean>(defaultRule.enableIgnoreExt);
  const ignoreExtTags = signal<string[]>([...defaultRule.ignoreExtensions]);
  const enableSizeLower = signal<boolean>(defaultRule.enableSizeLower);
  const sizeLowerVal = signal<string>(lowerInit.val);
  const sizeLowerUnit = signal<SizeUnit>(lowerInit.unit);
  const enableSizeUpper = signal<boolean>(defaultRule.enableSizeUpper);
  const sizeUpperVal = signal<string>(upperInit.val);
  const sizeUpperUnit = signal<SizeUnit>(upperInit.unit);
  const selectiveEnabled = signal<boolean>(true);
  const selectivePaths = signal<string[]>(
    editing ? [...editing.selectivePaths] : [],
  );

  const nasPickerOpen = signal<boolean>(false);
  const filterModalOpen = signal<boolean>(false);

  const currentAccount = () =>
    store.accounts().find((a) => a.id === nasAccId()) ??
    store.accounts()[0] ??
    null;

  const handlePickPcFolder = async () => {
    const picked = await store.pickLocalFolder(pcPath());
    if (picked) {
      pcPath.set(picked);
    }
  };

  const currentFilterDraft = (): FilterRuleDraft => ({
    ignoreDotfiles: ignoreDotfiles(),
    enableIgnoreExt: enableIgnoreExt(),
    ignoreExtTags: [...ignoreExtTags()],
    enableSizeLower: enableSizeLower(),
    sizeLowerVal: sizeLowerVal(),
    sizeLowerUnit: sizeLowerUnit(),
    enableSizeUpper: enableSizeUpper(),
    sizeUpperVal: sizeUpperVal(),
    sizeUpperUnit: sizeUpperUnit(),
    selectiveEnabled: selectiveEnabled(),
  });

  const applyFilterDraft = (next: FilterRuleDraft) => {
    ignoreDotfiles.set(next.ignoreDotfiles);
    enableIgnoreExt.set(next.enableIgnoreExt);
    ignoreExtTags.set([...next.ignoreExtTags]);
    enableSizeLower.set(next.enableSizeLower);
    sizeLowerVal.set(next.sizeLowerVal);
    sizeLowerUnit.set(next.sizeLowerUnit);
    enableSizeUpper.set(next.enableSizeUpper);
    sizeUpperVal.set(next.sizeUpperVal);
    sizeUpperUnit.set(next.sizeUpperUnit);
    selectiveEnabled.set(next.selectiveEnabled);
    filterModalOpen.set(false);
  };

  const handleStep2Next = () => {
    const trimmed = taskName().trim();
    if (!trimmed) {
      store.showToast("error", t("wizard.errEmptyTaskName"));
      return;
    }
    if (trimmed.length > 32) {
      store.showToast("error", t("wizard.errTaskNameTooLong"));
      return;
    }
    step.set(3);
  };

  const canCreateTask = () =>
    taskName().trim().length > 0 &&
    pcPath().trim().length > 0 &&
    nasPath().trim().length > 0 &&
    nasAccId() > 0;

  const handleSubmit = async () => {
    if (!canCreateTask()) {
      store.showToast("error", t("wizard.errMissingPaths"));
      return;
    }
    const lowerNum = Math.max(1, Number.parseInt(sizeLowerVal(), 10) || 10);
    const upperNum = Math.max(1, Number.parseInt(sizeUpperVal(), 10) || 10);
    const filterRule = {
      ignoreDotfiles: ignoreDotfiles(),
      enableIgnoreExt: enableIgnoreExt(),
      ignoreExtensions: ignoreExtTags(),
      enableSizeLower: enableSizeLower(),
      sizeLowerBound: lowerNum * unitMultiplier(sizeLowerUnit()),
      enableSizeUpper: enableSizeUpper(),
      sizeUpperBound: upperNum * unitMultiplier(sizeUpperUnit()),
    };

    const effectiveOpenCloud = mode() === "twoWay" ? openCloud() : false;
    const effectiveOpenMirror = mode() === "twoWay" ? false : openMirror();

    if (editing) {
      await store.updateTask({
        taskId: editing.id,
        name: taskName().trim(),
        mode: mode(),
        nasPath: nasPath().trim(),
        pcPath: pcPath().trim(),
        openCloud: effectiveOpenCloud,
        openMirror: effectiveOpenMirror,
        filterRule,
        selectivePaths: selectivePaths(),
      });
    } else {
      await store.createTask({
        nasAccId: nasAccId(),
        name: taskName().trim(),
        mode: mode(),
        nasPath: nasPath().trim(),
        pcPath: pcPath().trim(),
        openCloud: effectiveOpenCloud,
        openMirror: effectiveOpenMirror,
        filterRule,
        selectivePaths: selectivePaths(),
      });
    }
  };

  return (
    <>
      <Dialog
        open={true}
        accessibilityLabel={
          editing ? t("wizard.editTitle") : t("wizard.createTitle")
        }
        onOpenChange={({ open }) => {
          if (!open) store.closeTaskWizard();
        }}
      >
        <DialogContent
          showCloseButton={false}
          class="p-0 gap-0 overflow-hidden max-w-none w-auto"
        >
          <View
            testID="task-wizard-modal"
            class="w-[680px] h-[520px] bg-card overflow-hidden flex-col"
          >
            {/* Top Centered Title Header */}
            <View class="h-12 px-4 flex-row items-center justify-between">
              <View class="w-7" />
              <Text class="text-sm font-bold text-foreground">
                {editing ? t("wizard.editTitle") : t("wizard.createTitle")}
              </Text>
              <Button
                testID="close-task-wizard"
                variant="ghost"
                size="xs"
                iconOnly
                accessibilityLabel={t("common.cancel")}
                onPress={() => store.closeTaskWizard()}
              >
                <Icon icon={X} size={15} class="text-muted-foreground" />
              </Button>
            </View>

            {/* 3-Step Indicator Bar */}
            <View class="px-6 py-2.5 border-b border-border">
              <Stepper
                testID="wizard-stepper"
                step={step()}
                selectable
                accessibilityLabel={
                  editing ? t("wizard.editTitle") : t("wizard.createTitle")
                }
                onChange={({ step: nextStep }) => {
                  if (skipDeviceStep && nextStep === 1) return;
                  if (nextStep === 1 || nextStep === 2 || nextStep === 3) {
                    step.set(nextStep);
                  }
                }}
              >
                <StepperItem step={1}>{t("wizard.stepDevice")}</StepperItem>
                <StepperItem step={2}>{t("wizard.stepRules")}</StepperItem>
                <StepperItem step={3}>{t("wizard.stepPaths")}</StepperItem>
              </Stepper>
            </View>

            {step() === 1 ? (
              <StepDevice
                accounts={store.accounts}
                selectedAccountId={nasAccId}
                onSelectAccount={(id) => nasAccId.set(id)}
                onAddNas={() => {
                  store.closeTaskWizard();
                  store.openConnectModal();
                }}
                onCancel={() => store.closeTaskWizard()}
                onNext={() => {
                  if (nasAccId() > 0) step.set(2);
                }}
              />
            ) : null}

            {step() === 2 ? (
              <StepRules
                darkMode={store.darkMode}
                skipDeviceStep={skipDeviceStep}
                taskName={taskName}
                mode={mode}
                openCloud={openCloud}
                openMirror={openMirror}
                onTaskNameChange={(val) => taskName.set(val)}
                onModeChange={(val) => mode.set(val)}
                onToggleCloud={(checked) => openCloud.set(checked)}
                onToggleMirror={(checked) => openMirror.set(checked)}
                onShowToast={(type, text) => store.showToast(type, text)}
                onPrev={() => step.set(1)}
                onCancel={() => store.closeTaskWizard()}
                onNext={handleStep2Next}
              />
            ) : null}

            {step() === 3 ? (
              <StepPaths
                isEditing={editing !== null}
                pcPath={pcPath}
                nasPath={nasPath}
                canSubmit={canCreateTask}
                onPickPcPath={handlePickPcFolder}
                onOpenNasPicker={() => nasPickerOpen.set(true)}
                onPrev={() => step.set(2)}
                onOpenFilter={() => filterModalOpen.set(true)}
                onCancel={() => store.closeTaskWizard()}
                onSubmit={handleSubmit}
              />
            ) : null}
          </View>
        </DialogContent>
      </Dialog>

      {nasPickerOpen() ? (
        <NasFolderPickerModal
          store={store}
          account={currentAccount}
          nasAccId={nasAccId}
          initialSelection={nasPath()}
          onConfirm={(selected) => {
            nasPath.set(selected);
            nasPickerOpen.set(false);
          }}
          onClose={() => nasPickerOpen.set(false)}
        />
      ) : null}

      {filterModalOpen() ? (
        <FilterRulesModal
          mode={mode}
          nasPath={nasPath}
          initial={currentFilterDraft()}
          onConfirm={applyFilterDraft}
          onClose={() => filterModalOpen.set(false)}
        />
      ) : null}
    </>
  );
}
