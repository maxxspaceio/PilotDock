/**
 * 共享 UI 基础件（v0.2.0 从 App.tsx 抽出）：徽标、确认对话框、按钮样式、
 * 缓存切片/任务队列订阅钩子、Esc 浮层栈。新旧页面共用同一套规范：
 * 浅色白底钴蓝 #185CE5、徽标单义短文案 nowrap、危险操作默认聚焦取消。
 */
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import type { CachedSlice } from "./cache";
import { taskQueue } from "./tasks";

export const btnPrimary = "whitespace-nowrap rounded-lg bg-[#185CE5] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#0045B9] disabled:opacity-50";
export const btnGhost = "whitespace-nowrap rounded-lg border border-[#C3C6D7] bg-white px-4 py-2 text-[13px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50";
export const inputCls = "rounded-lg border border-[#C3C6D7] bg-white px-3 py-2 text-[13px] outline-none focus:border-[#185CE5] focus:ring-2 focus:ring-[#185CE5]/20";

/** 订阅缓存切片：切页回来直接拿到上次数据，不重扫 */
export function useSlice<T>(slice: CachedSlice<T>) {
  const state = useSyncExternalStore(slice.subscribe, slice.getSnapshot);
  useEffect(() => { void slice.ensure().catch(() => {}); }, [slice]);
  return state;
}

/** 后台任务队列快照：升级/安装等长操作后台串行执行，界面不锁死 */
export function useTasks() {
  return useSyncExternalStore(taskQueue.subscribe, taskQueue.getSnapshot);
}

/** 搜索防抖：输入即时响应，过滤计算等 120ms，避免每次按键重算大列表 */
export function useDebounced(value: string, ms = 120): string {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const t = window.setTimeout(() => setDebounced(value), ms);
    return () => window.clearTimeout(t);
  }, [value, ms]);
  return debounced;
}

/**
 * Esc 只关闭最上层浮层：全局栈，后打开的在栈顶。
 * 旧实现每个浮层各注册监听，抽屉上开卸载对话框时按 Esc 会两个一起关。
 */
const escapeStack: (() => void)[] = [];
export function useEscape(onClose: () => void, enabled = true) {
  const ref = useRef(onClose);
  ref.current = onClose;
  useEffect(() => {
    if (!enabled) return;
    const entry = () => ref.current();
    escapeStack.push(entry);
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Escape" && escapeStack[escapeStack.length - 1] === entry) {
        e.preventDefault();
        entry();
      }
    };
    window.addEventListener("keydown", handler);
    return () => {
      window.removeEventListener("keydown", handler);
      const i = escapeStack.indexOf(entry);
      if (i >= 0) escapeStack.splice(i, 1);
    };
  }, [enabled]);
}

/** Ctrl+K 聚焦搜索框 */
export function useSearchShortcut(ref: React.RefObject<HTMLInputElement>) {
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        ref.current?.focus();
        ref.current?.select();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [ref]);
}

/** 统一确认对话框（替代 window.confirm，与设计系统一致） */
export function ConfirmDialog({ title, body, confirmLabel, danger, busy: busyFlag, onCancel, onConfirm }: {
  title: string; body: React.ReactNode; confirmLabel: string; danger?: boolean;
  busy?: boolean; onCancel: () => void; onConfirm: () => void;
}) {
  useEscape(onCancel, !busyFlag);
  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/35 p-4"
      onClick={() => { if (!busyFlag) onCancel(); }}>
      <div className="modal w-[480px] max-w-full rounded-2xl bg-white p-5 shadow-2xl" role="alertdialog" aria-label={title}
        onClick={(e) => e.stopPropagation()}>
        <h2 className="text-[16px] font-bold">{title}</h2>
        <div className="mt-2 text-[13px] leading-relaxed text-[#434655]">{body}</div>
        <div className="mt-5 flex gap-2">
          {/* 危险操作默认聚焦「取消」，防回车误触删除/回滚 */}
          <button autoFocus={danger} className={btnGhost} onClick={onCancel} disabled={busyFlag}>取消</button>
          <div className="flex-1" />
          <button autoFocus={!danger} disabled={busyFlag} onClick={onConfirm}
            className={danger
              ? "rounded-lg bg-[#BA1A1A] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#93000A] disabled:opacity-50"
              : btnPrimary}>
            {busyFlag ? <><Spinner /> 执行中…</> : confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

export function Spinner() {
  return <span className="spinner" aria-hidden="true" />;
}


export function Badge({ tone, dot, className = "", children }: {
  tone: "green" | "amber" | "red" | "gray" | "blue";
  dot?: "green" | "gray";
  className?: string;
  children: React.ReactNode;
}) {
  const cls = {
    green: "bg-[#DCFCE7] text-[#064E2B]", amber: "bg-[#FEF3C7] text-[#78350F]",
    red: "bg-[#FFDAD6] text-[#93000A]", gray: "bg-[#E5EEFF] text-[#434655]",
    blue: "bg-[#185CE5] text-white",
  }[tone];
  // nowrap + shrink-0：徽标文字绝不竖排（真机教训：分类徽标被挤成竖排）
  return (
    <span className={`inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full px-2 py-0.5 text-[11px] font-semibold ${cls} ${className}`}>
      {dot && <span aria-hidden className={`h-1.5 w-1.5 shrink-0 rounded-full ${dot === "green" ? "bg-[#0E7C47]" : "bg-[#9AA3B2]"}`} />}
      {children}
    </span>
  );
}
