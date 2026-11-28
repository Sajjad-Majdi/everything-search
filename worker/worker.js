// Rust Taskbar AI wallpapers, the free path (2026-11-28).
// POST /v1/wallpaper  {prompt, width, height, id}  header x-rtb-app: APP_TOKEN
//   200: the picture (image/jpeg or image/png), header x-rtb-left = pictures left today for this install
//   4xx/5xx: {error: code, message}; codes: bad_request, unauthorized, install_day, quota_day, refused, busy
// The Cloudflare free allowance (10,000 neurons a day) is shared by every install, so there are two daily limits
// (UTC day): PER_INSTALL for each install id and GLOBAL for everyone. A failed picture gives its count back.
const MODEL = "@cf/black-forest-labs/flux-2-klein-4b";
const PER_INSTALL = 5;
const GLOBAL = 36;
const MAX_SIDE = 2048;

const json = (status, error, message, extra = {}) =>
  new Response(JSON.stringify({ error, message, ...extra }), { status, headers: { "content-type": "application/json" } });

// Persian (or Arabic) letters: translated to English first, the picture model reads English best
const hasPersian = (s) => /[؀-ۿ]/.test(s);
const side = (v, d) => {
  const n = Math.round(Number(v) || d);
  return Math.max(256, Math.min(MAX_SIDE, Math.ceil(n / 16) * 16));
};
const b64bytes = (b64) => {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
};

export class Quota {
  constructor(state) {
    this.sql = state.storage.sql;
    this.sql.exec("CREATE TABLE IF NOT EXISTS uses (day TEXT, id TEXT, n INTEGER, PRIMARY KEY (day, id))");
  }
  async fetch(req) {
    const { op, id } = await req.json();
    const day = new Date().toISOString().slice(0, 10);
    const get = (who) => this.sql.exec("SELECT n FROM uses WHERE day = ? AND id = ?", day, who).toArray()[0]?.n ?? 0;
    const add = (who, k) =>
      this.sql.exec("INSERT INTO uses (day, id, n) VALUES (?, ?, ?) ON CONFLICT (day, id) DO UPDATE SET n = MAX(0, n + ?)", day, who, Math.max(0, k), k);
    if (op === "take") {
      // old days go
      this.sql.exec("DELETE FROM uses WHERE day < ?", day);
      if (get("*") >= GLOBAL) return Response.json({ ok: false, why: "quota_day" });
      if (get(id) >= PER_INSTALL) return Response.json({ ok: false, why: "install_day" });
      add("*", 1);
      add(id, 1);
      return Response.json({ ok: true, left: PER_INSTALL - get(id) });
    }
    if (op === "give_back") {
      add("*", -1);
      add(id, -1);
      return Response.json({ ok: true });
    }
    if (op === "spent") {
      // Cloudflare said the day's allowance is gone: nobody gets more today
      add("*", GLOBAL);
      return Response.json({ ok: true });
    }
    return Response.json({ ok: false });
  }
}

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    if (url.pathname !== "/v1/wallpaper") return json(404, "not_found", "Not found");
    if (req.method !== "POST") return json(405, "bad_request", "POST only");
    if (!env.APP_TOKEN || req.headers.get("x-rtb-app") !== env.APP_TOKEN) return json(401, "unauthorized", "Unknown app");
    let body;
    try {
      body = await req.json();
    } catch {
      return json(400, "bad_request", "Send JSON");
    }
    const prompt = String(body.prompt || "").trim().slice(0, 800);
    const id = String(body.id || "").replace(/[^A-Za-z0-9-]/g, "").slice(0, 40);
    if (!prompt || id.length < 8) return json(400, "bad_request", "Prompt and install id needed");
    const width = side(body.width, 1920);
    const height = side(body.height, 1088);

    const quota = env.QUOTA.get(env.QUOTA.idFromName("all"));
    const q = (op) => quota.fetch("https://q/", { method: "POST", body: JSON.stringify({ op, id }) }).then((r) => r.json());
    const t = await q("take");
    if (!t.ok) {
      return t.why === "install_day"
        ? json(429, "install_day", `You made ${PER_INSTALL} free pictures today. More tomorrow.`)
        : json(429, "quota_day", "Today's free pictures are used up. More tomorrow.");
    }
    try {
      let text = prompt;
      if (hasPersian(prompt)) {
        try {
          const tr = await env.AI.run("@cf/meta/llama-3.1-8b-instruct-fast", {
            messages: [
              { role: "system", content: "Translate the user's Persian text into a short, faithful English image description. Keep every detail (colours, time of day, stars, weather). Answer with the English text only." },
              { role: "user", content: prompt },
            ],
            max_tokens: 200,
          });
          const en = String(tr?.response || "").trim().replace(/^["']|["']$/g, "");
          if (en && !hasPersian(en)) text = en;
        } catch {}
        if (text === prompt) {
          try {
            const tr = await env.AI.run("@cf/meta/m2m100-1.2b", { text: prompt, source_lang: "fa", target_lang: "en" });
            if (tr?.translated_text) text = tr.translated_text;
          } catch {}
        }
      }
      const form = new FormData();
      form.append("prompt", `${text}. A desktop wallpaper, wide landscape, high detail, no text, no watermark, no borders.`);
      form.append("width", String(width));
      form.append("height", String(height));
      const fr = new Response(form);
      const out = await env.AI.run(MODEL, { multipart: { body: fr.body, contentType: fr.headers.get("content-type") } });
      if (!out?.image) throw new Error("no image");
      const bytes = b64bytes(out.image);
      const png = bytes[0] === 0x89 && bytes[1] === 0x50;
      return new Response(bytes, {
        headers: { "content-type": png ? "image/png" : "image/jpeg", "x-rtb-left": String(t.left), "x-rtb-size": `${width}x${height}`, "x-rtb-prompt": encodeURIComponent(text).slice(0, 1500) },
      });
    } catch (e) {
      await q("give_back");
      const m = String(e?.message || e);
      if (/4006|daily free allocation|neurons/i.test(m)) {
        await q("spent");
        return json(429, "quota_day", "Today's free pictures are used up. More tomorrow.");
      }
      if (/nsfw|safety|flagged|prohibited|3030/i.test(m)) return json(400, "refused", "The picture was refused; try other words");
      return json(503, "busy", "The picture maker is busy; try again", { detail: m.slice(0, 200) });
    }
  },
};
