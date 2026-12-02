import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { blockNativeContextMenu } from "../shared/desktop";
import "./style.css";
type Claim = { handle: string; name: string; fields: string[] };
function SecretEntry() {
  useEffect(blockNativeContextMenu, []);
  const [claim, setClaim] = useState<Claim | null>(null),
    [pending, setPending] = useState(false),
    [error, setError] = useState("");
  const form = useRef<HTMLFormElement>(null),
    busy = useRef(false),
    actions = useRef({ save: () => {}, cancel: () => {} });
  function clear() {
    form.current?.querySelectorAll("input").forEach((input) => {
      input.value = "";
    });
  }
  useEffect(() => {
    let alive = true;
    void (async () => {
      for (let n = 0; n < 40 && alive; n++) {
        try {
          const value = await invoke<Claim>("claim_secret_request");
          if (alive) setClaim(value);
          return;
        } catch {
          await new Promise((resolve) => setTimeout(resolve, 50));
        }
      }
      if (alive) setError("秘密录入会话不可用，请返回配置重新录入。");
    })();
    return () => {
      alive = false;
      clear();
    };
  }, []);
  useEffect(() => {
    form.current?.querySelector("input")?.focus();
  }, [claim]);
  async function save() {
    if (!claim || busy.current) return;
    const inputs = [...form.current!.querySelectorAll("input")];
    const missing = inputs.find((input) => !input.value);
    if (missing) {
      setError("请录入已声明字段的秘密值，或取消本次保存。");
      missing.focus();
      return;
    }
    busy.current = true;
    setPending(true);
    setError("");
    const values = inputs.map((input) => input.value);
    clear();
    try {
      await invoke("submit_secret_save", {
        input: { handle: claim.handle, values },
      });
    } catch {
      setError("本次秘密录入已结束，请返回配置查看结果并重新录入。");
    } finally {
      values.fill("");
      clear();
      setClaim(null);
    }
  }
  async function cancel() {
    if (busy.current) return;
    busy.current = true;
    clear();
    try {
      await invoke("cancel_secret_save", { handle: claim?.handle ?? null });
    } catch {
      setError("无法确认会话状态，请返回配置查看结果。");
      busy.current = false;
    }
  }
  actions.current = { save: () => void save(), cancel: () => void cancel() };
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        event.stopPropagation();
        if (!event.repeat) actions.current.save();
      }
      if (event.key === "Escape") {
        event.preventDefault();
        actions.current.cancel();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
  return (
    <main aria-busy={pending}>
      <header>
        <h1>
          <img
            className="brand-mark"
            src="/conf.svg"
            alt="CONF"
            draggable={false}
          />
          {claim ? `为 ${claim.name} 录入秘密` : "录入秘密"}
        </h1>
        <p>秘密值不会显示在普通编辑器或历史中。确认后将与配置一起保存。</p>
      </header>
      <form
        ref={form}
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <section className="fields">
          {!claim && !error && <p>正在准备秘密录入…</p>}
          {claim?.fields.map((path, index) => (
            <label key={path} htmlFor={`secret-${index}`}>
              {path} 的秘密值
              <input
                id={`secret-${index}`}
                type="password"
                autoComplete="off"
                spellCheck={false}
                disabled={pending}
                aria-describedby="secret-error"
              />
            </label>
          ))}
        </section>
        {error && (
          <p id="secret-error" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button
            type="button"
            disabled={pending}
            onClick={() => void cancel()}
          >
            取消秘密录入
          </button>
          <button
            type="submit"
            className="primary"
            disabled={!claim || pending}
          >
            {pending ? "正在保存配置与秘密…" : "保存配置与秘密"}
          </button>
        </footer>
      </form>
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<SecretEntry />);
