import { View, effect } from "nsh";
import { Editor, type EditorRef } from "nsh/base";
import { os } from "./Desktop";

export function CodeField(props: { label: string; value: string; onChange: (value: string) => void; language?: string; placeholder?: string;
  error?: { line: number; message: string } | null; height?: number; id?: string }) {
  let editor: EditorRef | undefined;
  let reported = props.value;
  effect(() => {
    const value = props.value;
    if (value !== reported) { reported = value; editor?.setValue(value); }
  });
  const invalid = () => !!props.error;
  const box = os === "windows" ? "bg-foreground/5 border border-b-2" : "bg-background border";
  const edge = () => invalid() ? "border-destructive" : os === "windows" ? "border-foreground/10 border-b-foreground/40" : "border-foreground/15";
  return <View class={`overflow-hidden ${box} ${edge()}`} style={{ height: props.height ?? 268, borderRadius: os === "linux" ? 12 : os === "windows" ? 4 : 8 }}>
    <Editor ref={editor} testID={props.id} accessibilityLabel={props.label} defaultValue={reported}
      onChange={({ value }) => { reported = value; props.onChange(value); }}
      language={props.language ?? "yaml"} placeholder={props.placeholder} lineNumbers={false} folding={false} indentGuides={false} activeLine={false}
      tabSize={2} hardTabs={false} scrollBeyondLastLine={false} fontSize={os === "macos" ? 12 : 13} lineHeight={os === "macos" ? 19 : 20}
      diagnostics={props.error ? [{ range: { start: { line: props.error.line - 1, column: 0 },
        end: { line: props.error.line - 1, column: (props.value.split("\n")[props.error.line - 1] ?? "").length } }, message: props.error.message }] : []}
      classes={{ content: "px-3 py-2.5", placeholder: "text-muted-foreground" }} class="flex-1" />
  </View>;
}
