import { signal, Text, View, type Accessor } from "nsh";
import { Icon } from "nsh-icon";
import {
  ArrowDown,
  ArrowLeftRight,
  ArrowUp,
  ChevronDown,
  X,
} from "nsh-icon-lucide";
import {
  Button,
  Checkbox,
  Dialog,
  DialogContent,
  Input,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "nsh-longbridge";
import type { SyncMode } from "../../../adapters/syncGateway";
import { formatNasDisplayPath } from "../../assets";
import { t } from "../../i18n";
import { formatSyncModeLabel } from "../../utils/format";

export type SizeUnit = "KB" | "MB" | "GB";

const SIZE_UNITS: readonly SizeUnit[] = ["KB", "MB", "GB"];

export function unitMultiplier(unit: SizeUnit): number {
  if (unit === "KB") return 1024;
  if (unit === "MB") return 1024 * 1024;
  return 1024 * 1024 * 1024;
}

export function splitBytesToUnit(
  bytes: number,
  fallbackUnit: SizeUnit,
): { val: string; unit: SizeUnit } {
  const gb = 1024 * 1024 * 1024;
  const mb = 1024 * 1024;
  const kb = 1024;
  if (bytes >= gb && bytes % gb === 0) {
    return { val: String(bytes / gb), unit: "GB" };
  }
  if (bytes >= mb && bytes % mb === 0) {
    return { val: String(bytes / mb), unit: "MB" };
  }
  if (bytes >= kb) {
    return { val: String(Math.max(1, Math.round(bytes / kb))), unit: "KB" };
  }
  return { val: "10", unit: fallbackUnit };
}

function nextSizeUnit(cur: SizeUnit): SizeUnit {
  const idx = SIZE_UNITS.indexOf(cur);
  return SIZE_UNITS[(idx + 1) % SIZE_UNITS.length];
}

export interface FilterRuleDraft {
  ignoreDotfiles: boolean;
  enableIgnoreExt: boolean;
  ignoreExtTags: string[];
  enableSizeLower: boolean;
  sizeLowerVal: string;
  sizeLowerUnit: SizeUnit;
  enableSizeUpper: boolean;
  sizeUpperVal: string;
  sizeUpperUnit: SizeUnit;
  selectiveEnabled: boolean;
}

export interface FilterRulesModalProps {
  mode: Accessor<SyncMode>;
  nasPath: Accessor<string>;
  initial: FilterRuleDraft;
  onConfirm: (next: FilterRuleDraft) => void;
  onClose: () => void;
}

export function FilterRulesModal(props: FilterRulesModalProps) {
  const filterTab = signal<"rules" | "selective">("rules");
  const draftIgnoreDotfiles = signal<boolean>(props.initial.ignoreDotfiles);
  const draftEnableIgnoreExt = signal<boolean>(props.initial.enableIgnoreExt);
  const draftIgnoreExtTags = signal<string[]>([...props.initial.ignoreExtTags]);
  const draftExtInput = signal<string>("");
  const draftEnableSizeLower = signal<boolean>(props.initial.enableSizeLower);
  const draftSizeLowerVal = signal<string>(props.initial.sizeLowerVal);
  const draftSizeLowerUnit = signal<SizeUnit>(props.initial.sizeLowerUnit);
  const draftEnableSizeUpper = signal<boolean>(props.initial.enableSizeUpper);
  const draftSizeUpperVal = signal<string>(props.initial.sizeUpperVal);
  const draftSizeUpperUnit = signal<SizeUnit>(props.initial.sizeUpperUnit);
  const draftSelectiveEnabled = signal<boolean>(props.initial.selectiveEnabled);

  const commitDraftExtInput = (raw: string) => {
    const parts = raw
      .split(",")
      .map((s) => s.trim().toLowerCase().replace(/^\.+/, ""))
      .filter((s) => s.length > 0 && s !== "tmp" && s !== "temp");
    if (parts.length === 0) return;
    const next = [...draftIgnoreExtTags()];
    for (const part of parts) {
      if (!next.includes(part)) next.push(part);
    }
    draftIgnoreExtTags.set(next);
    draftExtInput.set("");
  };

  const handleConfirm = () => {
    if (draftExtInput().trim().length > 0) {
      commitDraftExtInput(draftExtInput());
    }
    props.onConfirm({
      ignoreDotfiles: draftIgnoreDotfiles(),
      enableIgnoreExt: draftEnableIgnoreExt(),
      ignoreExtTags: [...draftIgnoreExtTags()],
      enableSizeLower: draftEnableSizeLower(),
      sizeLowerVal: draftSizeLowerVal(),
      sizeLowerUnit: draftSizeLowerUnit(),
      enableSizeUpper: draftEnableSizeUpper(),
      sizeUpperVal: draftSizeUpperVal(),
      sizeUpperUnit: draftSizeUpperUnit(),
      selectiveEnabled: draftSelectiveEnabled(),
    });
  };

  const modeIcon = () =>
    props.mode() === "twoWay"
      ? ArrowLeftRight
      : props.mode() === "downloadOnly"
        ? ArrowDown
        : ArrowUp;

  return (
    <Dialog
      open={true}
      accessibilityLabel={t("wizard.filterModalTitle")}
      onOpenChange={({ open }) => {
        if (!open) props.onClose();
      }}
    >
      <DialogContent
        showCloseButton={false}
        class="p-0 gap-0 overflow-hidden max-w-none w-auto"
      >
        <View
          testID="filter-rules-modal"
          class="w-[620px] h-[450px] bg-card overflow-hidden flex-col"
        >
          <View class="h-12 px-4 flex-row items-center justify-between">
            <View class="w-7" />
            <Text class="text-sm font-bold text-foreground">
              {t("wizard.filterModalTitle")}
            </Text>
            <Button
              testID="close-filter-modal"
              variant="ghost"
              size="xs"
              iconOnly
              accessibilityLabel={t("common.cancel")}
              onPress={props.onClose}
            >
              <Icon icon={X} size={15} class="text-muted-foreground" />
            </Button>
          </View>

          <Tabs
            value={filterTab()}
            onChange={({ value }) =>
              filterTab.set(value === "selective" ? "selective" : "rules")
            }
            class="flex-1 flex-col"
          >
            <View class="px-5 border-b border-border">
              <TabsList
                variant="line"
                accessibilityLabel={t("wizard.filterModalTitle")}
              >
                <TabsTrigger testID="filter-tab-rules" value="rules">
                  {t("wizard.filterTabRules")}
                </TabsTrigger>
                <TabsTrigger testID="filter-tab-selective" value="selective">
                  {t("wizard.filterTabSelective")}
                </TabsTrigger>
              </TabsList>
            </View>

            <View class="flex-1 p-5 justify-between">
              <TabsContent value="rules" class="gap-4">
                <View class="flex-row items-center gap-2.5">
                  <Checkbox
                    testID="filter-toggle-lower"
                    checked={draftEnableSizeLower()}
                    onChange={({ checked }) =>
                      draftEnableSizeLower.set(checked)
                    }
                  >
                    {t("wizard.excludeSmaller")}
                  </Checkbox>

                  <Input
                    class="w-28"
                    size="sm"
                    value={draftSizeLowerVal()}
                    placeholder="10"
                    accessibilityLabel={t("wizard.excludeSmaller")}
                    onChange={({ value }) => draftSizeLowerVal.set(value)}
                  />

                  <Button
                    testID="filter-lower-unit-btn"
                    variant="outline"
                    size="sm"
                    class="w-16 justify-between px-2.5"
                    onPress={() =>
                      draftSizeLowerUnit.set(nextSizeUnit(draftSizeLowerUnit()))
                    }
                  >
                    <Text class="text-xs text-foreground">
                      {draftSizeLowerUnit()}
                    </Text>
                    <Icon
                      icon={ChevronDown}
                      size={12}
                      class="text-muted-foreground"
                    />
                  </Button>

                  <Text class="text-sm text-foreground">
                    {t("wizard.filesSuffix")}
                  </Text>
                </View>

                <View class="flex-row items-center gap-2.5">
                  <Checkbox
                    testID="filter-toggle-upper"
                    checked={draftEnableSizeUpper()}
                    onChange={({ checked }) =>
                      draftEnableSizeUpper.set(checked)
                    }
                  >
                    {t("wizard.excludeLarger")}
                  </Checkbox>

                  <Input
                    class="w-28"
                    size="sm"
                    value={draftSizeUpperVal()}
                    placeholder="10"
                    accessibilityLabel={t("wizard.excludeLarger")}
                    onChange={({ value }) => draftSizeUpperVal.set(value)}
                  />

                  <Button
                    testID="filter-upper-unit-btn"
                    variant="outline"
                    size="sm"
                    class="w-16 justify-between px-2.5"
                    onPress={() =>
                      draftSizeUpperUnit.set(nextSizeUnit(draftSizeUpperUnit()))
                    }
                  >
                    <Text class="text-xs text-foreground">
                      {draftSizeUpperUnit()}
                    </Text>
                    <Icon
                      icon={ChevronDown}
                      size={12}
                      class="text-muted-foreground"
                    />
                  </Button>

                  <Text class="text-sm text-foreground">
                    {t("wizard.filesSuffix")}
                  </Text>
                </View>

                <Checkbox
                  testID="filter-toggle-dotfiles"
                  checked={draftIgnoreDotfiles()}
                  onChange={({ checked }) => draftIgnoreDotfiles.set(checked)}
                >
                  {t("wizard.excludeDotfiles")}
                </Checkbox>

                <View class="gap-2">
                  <Checkbox
                    testID="filter-toggle-ext"
                    checked={draftEnableIgnoreExt()}
                    onChange={({ checked }) =>
                      draftEnableIgnoreExt.set(checked)
                    }
                  >
                    {t("wizard.excludeExtLabel")}
                  </Checkbox>

                  <View class="ml-6 gap-2">
                    <View class="min-h-10 px-2 py-1.5 rounded-md border border-input bg-muted flex-row flex-wrap items-center gap-1.5">
                      {draftIgnoreExtTags().map((tag) => (
                        <View class="flex-row items-center gap-1 px-2 py-0.5 rounded-sm bg-card border border-border">
                          <Text class="text-xs text-foreground">{tag}</Text>
                          <Button
                            variant="ghost"
                            size="xs"
                            iconOnly
                            accessibilityLabel={tag}
                            onPress={() =>
                              draftIgnoreExtTags.set(
                                draftIgnoreExtTags().filter(
                                  (tagItem) => tagItem !== tag,
                                ),
                              )
                            }
                            class="w-4 h-4 p-0"
                          >
                            <Icon
                              icon={X}
                              size={10}
                              class="text-muted-foreground"
                            />
                          </Button>
                        </View>
                      ))}
                      <View class="min-w-24 flex-1">
                        <Input
                          testID="filter-ext-input"
                          variant="unstyled"
                          size="xs"
                          value={draftExtInput()}
                          placeholder={t("wizard.excludeExtPlaceholder")}
                          accessibilityLabel={t("wizard.excludeExtLabel")}
                          onChange={({ value }) => {
                            if (value.includes(",")) {
                              commitDraftExtInput(value);
                            } else {
                              draftExtInput.set(value);
                            }
                          }}
                        />
                      </View>
                    </View>
                    <Text class="text-xs text-muted-foreground">
                      {t("wizard.excludeExtHint")}
                    </Text>
                  </View>
                </View>
              </TabsContent>

              <TabsContent value="selective" class="flex-1">
                <View
                  testID="filter-selective-panel"
                  class="flex-1 rounded-lg border border-border bg-muted p-4 mb-3.5 gap-3"
                >
                  <View class="flex-row items-center gap-2.5">
                    <Checkbox
                      checked={draftSelectiveEnabled()}
                      accessibilityLabel={formatSyncModeLabel(props.mode())}
                      onChange={({ checked }) =>
                        draftSelectiveEnabled.set(checked)
                      }
                    />
                    <View class="w-6 h-6 rounded-full bg-primary items-center justify-center">
                      <Icon
                        icon={modeIcon()}
                        size={13}
                        class="text-primary-foreground"
                      />
                    </View>
                    <Text
                      testID="selective-sync-mode-label"
                      class="text-sm font-semibold text-foreground"
                    >
                      {formatSyncModeLabel(props.mode())}
                    </Text>
                  </View>

                  {props.nasPath() ? (
                    <Text class="text-xs text-muted-foreground ml-7">
                      {t("wizard.syncRootPrefix", {
                        path: formatNasDisplayPath(props.nasPath()),
                      })}
                    </Text>
                  ) : null}
                </View>
              </TabsContent>

              <View class="flex-row justify-end gap-2.5">
                <Button variant="outline" size="md" onPress={props.onClose}>
                  {t("common.cancel")}
                </Button>
                <Button
                  testID="filter-modal-confirm-btn"
                  variant="default"
                  size="md"
                  onPress={handleConfirm}
                >
                  {t("common.confirm")}
                </Button>
              </View>
            </View>
          </Tabs>
        </View>
      </DialogContent>
    </Dialog>
  );
}
