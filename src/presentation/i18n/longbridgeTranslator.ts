import { setTranslator, type Label } from "nsh-longbridge";
import type { SupportedLocale } from "./index";

const ZH_CN_LABELS: Partial<Record<Label, string>> = {
  loading: "加载中…",
  close: "关闭",
  back: "返回",
  previous: "上一步",
  next: "下一步",
  "no-items": "暂无可选项",
  clear: "清除",
  remove: "移除",
  cancel: "取消",
  apply: "应用",
  done: "完成",
  search: "搜索",
  create: "创建",
  "show-password": "显示密码",
  "count-selected": "已选 %{count} 项",
  "clear-selection": "清除选择",
  "select-row": "选择行",
  "select-all": "全选",
  "close-tab-hint": "关闭标签页",
  "command-palette": "命令面板",
  breadcrumb: "路径导航",
  "step-of": "步骤",
  "step-of-completed": "已完成",
  "more-tabs": "更多标签页",
  "previous-month": "上个月",
  "next-month": "下个月",
  time: "时间",
  "pick-a-date": "选择日期",
  "go-to-previous-page": "上一页",
  "go-to-next-page": "下一页",
  pagination: "分页",
  "value-range": "数值范围",
  "start-date": "开始日期",
  "end-date": "结束日期",
  date: "日期",
  "weekday-0": "日",
  "weekday-1": "一",
  "weekday-2": "二",
  "weekday-3": "三",
  "weekday-4": "四",
  "weekday-5": "五",
  "weekday-6": "六",
};

export function syncLongbridgeTranslator(effectiveLocale: SupportedLocale): void {
  if (effectiveLocale === "zh-CN") {
    setTranslator((key) => ZH_CN_LABELS[key] ?? null);
  } else {
    setTranslator(null);
  }
}
