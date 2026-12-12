import { createContext, useContext, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties, KeyboardEvent, ReactNode, RefObject } from "react";

const MenuContext = createContext<{
  openMenu: string | null;
  setOpenMenu: (value: string | null) => void;
} | null>(null);

function menuItems(panel: HTMLElement): HTMLElement[] {
  return Array.from(panel.querySelectorAll<HTMLElement>(".menu-item")).filter((item) =>
    item.closest('[role="menu"]') === panel && !item.matches(":disabled,.menu-item-disabled"));
}

function focusItem(item: HTMLElement | undefined) {
  if (!item) return;
  if (!item.hasAttribute("tabindex")) item.tabIndex = -1;
  item.focus();
}

function navigateMenu(event: KeyboardEvent<HTMLDivElement>) {
  const items = menuItems(event.currentTarget);
  const active = document.activeElement as HTMLElement | null;
  if ((event.key === "Enter" || event.key === " ") && active && items.includes(active)
    && !active.matches("button,a,input,select,textarea")) {
    event.preventDefault();
    event.stopPropagation();
    active.click();
    return;
  }
  if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
  event.preventDefault();
  event.stopPropagation();
  const index = items.indexOf(document.activeElement as HTMLElement);
  const next = event.key === "Home" ? 0 : event.key === "End" ? items.length - 1
    : event.key === "ArrowDown" ? (index + 1) % items.length : (index <= 0 ? items.length : index) - 1;
  focusItem(items[next]);
}

function useMenuPosition(open: boolean, trigger: RefObject<HTMLButtonElement | null>,
  panel: RefObject<HTMLDivElement | null>, nested: boolean) {
  const [position, setPosition] = useState<CSSProperties>({});
  useLayoutEffect(() => {
    if (!open) return;
    const place = () => {
      if (!trigger.current || !panel.current) return;
      const anchor = trigger.current.getBoundingClientRect();
      const box = panel.current.getBoundingClientRect();
      const width = document.documentElement.clientWidth, height = window.innerHeight;
      let left = nested ? anchor.right - 1 : anchor.left;
      if (left + box.width > width - 8) left = nested ? anchor.left - box.width + 1 : width - box.width - 8;
      let top = nested ? anchor.top : anchor.bottom;
      if (!nested && top + box.height > height - 8) top = anchor.top - box.height;
      setPosition({
        left: Math.max(8, Math.min(left, width - box.width - 8)),
        top: Math.max(8, Math.min(top, height - box.height - 8)),
      });
    };
    place();
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [open, nested, panel, trigger]);
  return position;
}

export function MenuBar({ children }: { children: ReactNode }) {
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const dismiss = (event: MouseEvent) => {
      if (ref.current && !ref.current.contains(event.target as Node)) setOpenMenu(null);
    };
    document.addEventListener("mousedown", dismiss);
    return () => document.removeEventListener("mousedown", dismiss);
  }, []);
  return <MenuContext.Provider value={{ openMenu, setOpenMenu }}>
    <div className="menu-bar-menus" ref={ref} onKeyDown={(event) => {
      if (event.key === "Escape" && openMenu !== null) {
        event.preventDefault();
        event.stopPropagation();
        const trigger = ref.current?.querySelector<HTMLButtonElement>('.menu-dropdown-trigger[aria-expanded="true"]');
        setOpenMenu(null);
        trigger?.focus();
      }
    }}>{children}</div>
  </MenuContext.Provider>;
}

export function MenuDropdown({ label, children }: { label: string; children: ReactNode }) {
  const context = useContext(MenuContext);
  if (!context) throw new Error("MenuDropdown must be inside MenuBar");
  const { openMenu, setOpenMenu } = context;
  const open = openMenu === label;
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const focusEdge = useRef<"first" | "last" | null>(null);
  const position = useMenuPosition(open, trigger, panel, false);
  useLayoutEffect(() => {
    if (!open || !panel.current || !focusEdge.current) return;
    const items = menuItems(panel.current);
    focusItem(focusEdge.current === "last" ? items[items.length - 1] : items[0]);
    focusEdge.current = null;
  }, [open]);
  return <div className="menu-dropdown">
    <button ref={trigger} className="menu-dropdown-trigger" aria-haspopup="menu" aria-expanded={open} aria-controls={open ? id : undefined}
      onClick={() => setOpenMenu(open ? null : label)}
      onMouseEnter={() => { if (openMenu && !open) setOpenMenu(label); }}
      onKeyDown={(event) => {
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          event.preventDefault();
          focusEdge.current = event.key === "ArrowDown" ? "first" : "last";
          if (open && panel.current) {
            const items = menuItems(panel.current);
            focusItem(focusEdge.current === "last" ? items[items.length - 1] : items[0]);
            focusEdge.current = null;
          } else setOpenMenu(label);
        }
      }}>{label}</button>
    {open && <div ref={panel} id={id} role="menu" aria-label={label} className="menu-dropdown-panel" style={position}
      onClick={() => setOpenMenu(null)} onKeyDown={(event) => {
        navigateMenu(event);
        if (event.key === "Escape") {
          event.preventDefault(); event.stopPropagation(); setOpenMenu(null); trigger.current?.focus();
        } else if (event.key === "Tab") setOpenMenu(null);
      }}>{children}</div>}
  </div>;
}

export function MenuSubmenu({ label, disabled = false, children }: {
  label: string; disabled?: boolean; children: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const pendingFocus = useRef(false);
  const closeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const id = useId();
  const position = useMenuPosition(open, trigger, panel, true);
  const cancelClose = () => {
    if (closeTimer.current !== null) clearTimeout(closeTimer.current);
    closeTimer.current = null;
  };
  const expand = (focus = false) => {
    cancelClose();
    if (disabled) return;
    pendingFocus.current = focus;
    if (open && focus && panel.current) { focusItem(menuItems(panel.current)[0]); pendingFocus.current = false; }
    setOpen(true);
  };
  useEffect(() => () => { if (closeTimer.current !== null) clearTimeout(closeTimer.current); }, []);
  useEffect(() => { if (disabled) setOpen(false); }, [disabled]);
  useLayoutEffect(() => {
    if (open && panel.current && pendingFocus.current) {
      focusItem(menuItems(panel.current)[0]); pendingFocus.current = false;
    }
  }, [open]);
  return <div className="menu-submenu" onMouseEnter={() => expand()} onMouseLeave={() => {
    cancelClose(); closeTimer.current = setTimeout(() => setOpen(false), 180);
  }} onBlur={(event) => {
    if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
  }}>
    <button ref={trigger} type="button" role="menuitem" className="menu-item menu-submenu-trigger"
      disabled={disabled} aria-haspopup="menu" aria-expanded={open && !disabled} aria-controls={open && !disabled ? id : undefined}
      onClick={(event) => { event.stopPropagation(); expand(true); }}
      onKeyDown={(event) => {
        if (event.key === "ArrowRight") { event.preventDefault(); event.stopPropagation(); expand(true); }
      }}>
      {label}<svg className="menu-submenu-arrow" viewBox="0 0 12 12" aria-hidden="true"><path d="m4 2 4 4-4 4" /></svg>
    </button>
    {open && !disabled && <div ref={panel} role="menu" aria-label={label} id={id}
      className="menu-dropdown-panel menu-submenu-panel" style={position} onKeyDown={(event) => {
        navigateMenu(event);
        if (event.key === "ArrowLeft" || event.key === "Escape") {
          event.preventDefault(); event.stopPropagation(); setOpen(false); trigger.current?.focus();
        }
      }}>{children}</div>}
  </div>;
}
