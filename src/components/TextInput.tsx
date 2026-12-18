import type { InputHTMLAttributes } from "react";

/** Text input with autocapitalize, autocorrect, and spellcheck off, for names, paths, and patterns. */
export function TextInput(props: InputHTMLAttributes<HTMLInputElement>) {
  return <input autoCapitalize="off" autoCorrect="off" spellCheck={false} {...props} />;
}
