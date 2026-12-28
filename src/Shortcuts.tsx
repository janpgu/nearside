import { useState, useEffect, useEffectEvent } from "react";

const storage = "nearside.shortcuts";
const defaults = {
  home: "F6",
  switcher: "F7",
  screenshot: "F8",
  record: "F9",
  floating: "F10",
  borderless: "F11",
};
type Action = keyof typeof defaults;
type Bindings = Record<Action, string>;
const titles: Bindings = {
  home: "Home",
  switcher: "App switcher",
  screenshot: "Screenshot",
  record: "Start or stop recording",
  floating: "Picture in picture",
  borderless: "Borderless",
};
const actions = Object.keys(defaults) as Action[];
const keys = ["F2", "F3", "F4", "F6", "F7", "F8", "F9", "F10", "F11"];

function load(): Bindings {
  try {
    const saved = JSON.parse(localStorage.getItem(storage) ?? "null") as Record<
      string,
      unknown
    > | null;
    if (!saved) return defaults;
    const bindings = { ...defaults };
    const used = new Set<string>();
    for (const action of actions) {
      const key = saved[action];
      if (typeof key !== "string") return defaults;
      if (key !== "") {
        if (!keys.includes(key) || used.has(key)) return defaults;
        used.add(key);
      }
      bindings[action] = key;
    }
    return bindings;
  } catch {
    // Invalid or unavailable WebView storage.
  }
  return defaults;
}

export function useShortcuts(
  active: boolean,
  invoke: (action: Action) => void,
) {
  const [values, set] = useState(load);
  const [problem, setProblem] = useState("");
  const run = useEffectEvent(invoke);
  useEffect(() => {
    if (!active) return;
    function press(event: KeyboardEvent) {
      if (
        event.altKey ||
        event.ctrlKey ||
        event.metaKey ||
        event.shiftKey ||
        event.isComposing ||
        !event.key
      )
        return;
      const action = actions.find((action) => values[action] === event.key);
      if (!action) return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat && !document.querySelector("dialog[open]")) run(action);
    }
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
  }, [active, values]);
  function save(next: Bindings) {
    set(next);
    try {
      localStorage.setItem(storage, JSON.stringify(next));
      setProblem("");
    } catch {
      setProblem("These shortcuts will last until Nearside closes.");
    }
  }
  return { values, problem, save };
}

export function ShortcutSettings({
  shortcuts,
}: {
  shortcuts: ReturnType<typeof useShortcuts>;
}) {
  const { values, save, problem } = shortcuts;
  return (
    <details>
      <summary>Keyboard shortcuts</summary>
      <p>Use these keys in the live mirror. Choose Off to free a key.</p>
      <section>
        {actions.map((action) => (
          <label key={action}>
            {titles[action]}
            <select
              aria-label={titles[action] + " shortcut"}
              value={values[action]}
              onChange={(e) => save({ ...values, [action]: e.target.value })}
            >
              <option value="">Off</option>
              {keys.map((key) => (
                <option
                  key={key}
                  disabled={actions.some(
                    (other) => other !== action && values[other] === key,
                  )}
                >
                  {key}
                </option>
              ))}
            </select>
          </label>
        ))}
        <button onClick={() => save(defaults)}>Reset shortcuts</button>
      </section>
      {problem && <p role="alert">{problem}</p>}
    </details>
  );
}
