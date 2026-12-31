const TERM_COLOURS = 6;

export interface Theme {
  ink: string;
  soft: string;
  line: string;
  paper: string;
  alarm: string;
  terms: string[];
  text: string;
  mono: string;
}

/** Reads the colours that the canvas needs from the stylesheet. */
export function readTheme(): Theme {
  const style = getComputedStyle(document.documentElement);
  const read = (name: string) => style.getPropertyValue(name).trim();
  return {
    ink: read("--ink"),
    soft: read("--ink-soft"),
    line: read("--line"),
    paper: read("--paper"),
    alarm: read("--alarm"),
    terms: Array.from({ length: TERM_COLOURS }, (_, i) => read(`--term-${i}`)),
    text: read("--font-text"),
    mono: read("--font-mono"),
  };
}

export const termColour = (theme: Theme, term: number) => (term === 0 ? theme.soft : theme.terms[term % TERM_COLOURS]);
export const termVariable = (term: number) => (term === 0 ? "var(--ink-soft)" : `var(--term-${term % TERM_COLOURS})`);
