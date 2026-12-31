import { el } from "../dom";
import type { Point } from "./ring";

export interface MenuItem {
  label: string;
  run: () => void;
}

/** A small menu of actions that opens next to a machine. */
export class Menu {
  private readonly element = el("div", { class: "menu", role: "menu", hidden: true });
  private opener: HTMLElement | null = null;

  constructor(private readonly parent: HTMLElement) {
    parent.append(this.element);
    document.addEventListener("pointerdown", (event) => {
      const target = event.target as Node;
      if (!this.element.contains(target) && !this.opener?.contains(target)) this.close();
    });
    this.element.addEventListener("keydown", (event) => this.onKey(event));
  }

  toggle(opener: HTMLElement, at: Point, items: MenuItem[]): void {
    if (this.opener === opener) return this.close();
    this.opener = opener;
    this.element.replaceChildren(...items.map((item) => this.button(item)));
    this.element.hidden = false;
    const { offsetWidth, offsetHeight } = this.element;
    const x = Math.min(Math.max(at.x - offsetWidth / 2, 4), this.parent.clientWidth - offsetWidth - 4);
    const y = Math.min(at.y, this.parent.clientHeight - offsetHeight - 4);
    this.element.style.transform = `translate(${x}px, ${y}px)`;
    (this.element.firstElementChild as HTMLElement).focus({ preventScroll: true });
  }

  close(): void {
    if (this.element.contains(document.activeElement)) this.opener?.focus({ preventScroll: true });
    this.element.hidden = true;
    this.opener = null;
  }

  private button({ label, run }: MenuItem): HTMLButtonElement {
    const onclick = () => {
      this.close();
      run();
    };
    return el("button", { type: "button", role: "menuitem", onclick }, label);
  }

  private onKey(event: KeyboardEvent): void {
    const items = [...this.element.children] as HTMLElement[];
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === "Escape") this.close();
    else if (step) items[(items.indexOf(event.target as HTMLElement) + step + items.length) % items.length].focus();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
}
