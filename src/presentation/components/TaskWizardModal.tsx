import { signal, Text, View } from "nsh";
import {
  defaultFilterRule,
  type SyncMode,
} from "../../adapters/syncGateway";
import { t } from "../i18n";
import type { SyncStore } from "../state/createSyncStore";
import { getPalette } from "../theme";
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
  const p = () => getPalette(store.darkMode());
  const editing = store.editingTask();
  const skipDeviceStep = store.wizardSkipDeviceStep() || editing !== null;
  const initialAccounts = store.accounts();
  const defaultRule = editing ? editing.filterRule : defaultFilterRule();

  const step = signal<1 | 2 | 3>(skipDeviceStep ? 2 : 1);

  const initialAccId = editing
    ? editing.nasAccId
    : store.wizardInitialAccountId() ?? initialAccounts[0]?.id ?? 0;
  const nasAccId = signal<number>(initialAccId);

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

  const renderStepPill = (num: 1 | 2 | 3, getLabel: () => string) => (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
      <View
        style={{
          width: 22,
          height: 22,
          borderRadius: 11,
          backgroundColor: step() === num ? p().primary : p().surfaceAlt,
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <Text
          style={{
            fontSize: 12,
            fontWeight: "700",
            color: step() === num ? "#FFFFFF" : p().textMuted,
          }}
        >
          {String(num)}
        </Text>
      </View>
      <Text
        style={{
          fontSize: 13,
          fontWeight: step() === num ? "700" : "500",
          color: step() === num ? p().textPrimary : p().textMuted,
        }}
      >
        {getLabel()}
      </Text>
    </View>
  );

  return (
    <View
      testID="task-wizard-modal"
      style={{
        position: "absolute",
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
        backgroundColor: p().backdrop,
        alignItems: "center",
        justifyContent: "center",
        padding: 18,
      }}
    >
      <View
        style={{
          width: 680,
          height: 510,
          backgroundColor: p().surface,
          borderRadius: 10,
          borderWidth: 1,
          borderColor: p().borderStrong,
          overflow: "hidden",
          flexDirection: "column",
        }}
      >
        <View
          style={{
            height: 48,
            paddingHorizontal: 16,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
          }}
        >
          <View style={{ width: 28 }} />
          <Text
            style={{
              fontSize: 15,
              fontWeight: "700",
              color: p().textPrimary,
            }}
          >
            {editing ? t("wizard.editTitle") : t("wizard.createTitle")}
          </Text>
          <View
            testID="close-task-wizard"
            onPress={() => store.closeTaskWizard()}
            style={{
              width: 28,
              height: 28,
              borderRadius: 6,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Text style={{ fontSize: 16, color: p().textSecondary }}>×</Text>
          </View>
        </View>

        <View
          testID="wizard-stepper"
          style={{
            height: 44,
            marginHorizontal: 20,
            borderBottomWidth: 1,
            borderBottomColor: p().border,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-evenly",
          }}
        >
          {renderStepPill(1, () => t("wizard.stepDevice"))}
          <Text style={{ fontSize: 12, color: p().textMuted }}>{">"}</Text>
          {renderStepPill(2, () => t("wizard.stepRules"))}
          <Text style={{ fontSize: 12, color: p().textMuted }}>{">"}</Text>
          {renderStepPill(3, () => t("wizard.stepPaths"))}
        </View>

        {step() === 1 ? (
          <StepDevice
            darkMode={store.darkMode}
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
            onToggleCloud={() => openCloud.set(!openCloud())}
            onToggleMirror={() => openMirror.set(!openMirror())}
            onShowToast={(type, text) => store.showToast(type, text)}
            onPrev={() => step.set(1)}
            onCancel={() => store.closeTaskWizard()}
            onNext={handleStep2Next}
          />
        ) : null}

        {step() === 3 ? (
          <StepPaths
            darkMode={store.darkMode}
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
          darkMode={store.darkMode}
          mode={mode}
          nasPath={nasPath}
          initial={currentFilterDraft()}
          onConfirm={applyFilterDraft}
          onClose={() => filterModalOpen.set(false)}
        />
      ) : null}
    </View>
  );
}
