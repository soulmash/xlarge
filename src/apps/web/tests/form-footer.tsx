import { createMemo, createSignal } from "solid-js";
import { render } from "@solidjs/web";
import { FormFooter } from "../src/form_footer";

/** Draw the footer and keep the handles a re-render must not replace. */
export function mount(root: HTMLElement) {
  const [label, setLabel] = createSignal("Delegate");
  const [disabled, setDisabled] = createSignal(false);
  const [fields, setFields] = createSignal([{ input: "date", field: "date" }]);
  const [notice, setNotice] = createSignal("");
  const showNotice = createMemo(
    () => fields().some((field) => field.input === "email" || field.field === "email") && notice() !== "",
  );
  render(
    () => (
      <FormFooter
        label={label}
        disabled={disabled}
        onCancel={() => undefined}
        cancelLabel={() => "Cancel"}
        showNotice={showNotice}
        notice={notice}
        noticeLabel={() => "privacy"}
      />
    ),
    root,
  );
  return { setLabel, setDisabled, setFields, setNotice };
}
