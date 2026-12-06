"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

import {
  ArrowLeft,
  Box,
  Download,
  ExternalLink,
  Loader2,
  RefreshCw,
  Search,
  Server,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useI18n } from "@/components/i18n/use-i18n";
import { useInstancePath } from "@/hooks/use-instance-path";
import { isTauriRuntime } from "@/lib/tauri-runtime";

interface Item {
  id: string;
  uid: string;
  source: string;
  title: string;
  category?: string | null;
  tags: string[];
  cover_url?: string | null;
  author?: string | null;
  page_url?: string | null;
  file_format?: string | null;
  file_size?: number | null;
  dim?: { x?: number | null; y?: number | null; z?: number | null } | null;
  block_count?: number | null;
  game_version?: string | null;
}

interface Page {
  items: Item[];
  total?: number | null;
  page: number;
  limit: number;
  has_more: boolean;
}

interface SourceInfo {
  id: string;
  name: string;
  capabilities: string[];
  note?: string | null;
}

interface Health {
  ok: boolean;
  version: string;
  sources: number;
  ids: string[];
}

const BASE_KEY = "redapi.baseUrl";
const EXE_KEY = "redapi.exePath";
const DEFAULT_BASE = "http://127.0.0.1:8787";
const PAGE_SIZE = 24;
const COVER_CONCURRENCY = 6;

const SORTS = [
  { value: "", key: "tools.projections.sortLatest" },
  { value: "popular", key: "tools.projections.sortPopular" },
  { value: "oldest", key: "tools.projections.sortOldest" },
] as const;

/** 从条目上取扩展名，缺省按 litematic */
function extOf(it: Item): string {
  const f = (it.file_format || "").toLowerCase();
  if (f.includes("schem")) return "schematic";
  if (f.includes("nbt")) return "nbt";
  return "litematic";
}

/** 文件名：标题优先，去掉路径非法字符由后端再兜一次 */
function nameOf(it: Item): string {
  const base = (it.title || it.id).trim();
  return `${base}.${extOf(it)}`;
}

function fmtSize(n?: number | null): string {
  if (!n) return "";
  if (n > 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(n / 1024))} KB`;
}

/** 只出教程、没有投影的源，列表和来源下拉都不要 */
const WIKI_SOURCES = ["konata"];

function dropWiki(list: Item[]): Item[] {
  return list.filter((it) => !WIKI_SOURCES.includes(it.source));
}

/** 浏览器里直接连服务（CORS 由服务端放开 localhost），Tauri 里走 invoke */
const inTauri = typeof window !== "undefined" && isTauriRuntime();

function openUrl(url: string) {
  if (!url) return;
  if (inTauri) invoke("open_external", { url }).catch(() => {});
  else window.open(url, "_blank");
}

interface WikiEntry {
  id: string;
  title: string;
  description?: string;
  category?: string | null;
  page_url?: string | null;
}

/** wiki 列表 + 详情，单独一块免得主组件太长 */
function WikiPanel({
  items,
  loading,
  err,
  detail,
  onOpen,
  onClose,
  onSource,
  empty,
}: {
  items: WikiEntry[];
  loading: boolean;
  err: string | null;
  detail: WikiEntry | null;
  onOpen: (id: string) => void;
  onClose: () => void;
  onSource: (url: string) => void;
  empty: string;
}) {
  if (detail) {
    return (
      <div className="max-w-2xl mx-auto space-y-3">
        <div className="flex items-center gap-2">
          <Button variant="ghost" size="sm" className="h-7 gap-1" onClick={onClose}>
            <ArrowLeft className="size-3.5" />
            Wiki
          </Button>
          {detail.page_url && (
            <Button
              variant="outline"
              size="sm"
              className="h-7 gap-1"
              onClick={() => onSource(detail.page_url || "")}
            >
              <ExternalLink className="size-3" />
              原站
            </Button>
          )}
        </div>
        <div className="rounded-xl border border-border bg-card p-4 space-y-2">
          <h2 className="text-base font-semibold">{detail.title}</h2>
          {detail.category && (
            <Badge variant="outline" className="text-[10px]">
              {detail.category}
            </Badge>
          )}
          <p className="text-xs leading-relaxed whitespace-pre-wrap text-muted-foreground">
            {detail.description || ""}
          </p>
        </div>
      </div>
    );
  }

  if (loading) {
    return (
      <div className="py-20 flex items-center justify-center gap-2 text-xs text-muted-foreground">
        <Loader2 className="size-4 animate-spin" />
        loading
      </div>
    );
  }
  if (err) {
    return <div className="py-20 text-center text-xs text-muted-foreground">{err}</div>;
  }
  if (items.length === 0) {
    return <div className="py-20 text-center text-xs text-muted-foreground">{empty}</div>;
  }
  return (
    <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
      {items.map((w) => (
        <button
          key={w.id}
          onClick={() => onOpen(w.id)}
          className="text-left rounded-xl border border-border bg-card p-3 hover:border-primary/40 transition-colors"
        >
          <div className="flex items-center gap-2">
            <span className="text-sm font-medium truncate">{w.title}</span>
            {w.category && (
              <Badge variant="outline" className="text-[9px] shrink-0">
                {w.category}
              </Badge>
            )}
          </div>
          <p className="mt-1 text-[11px] text-muted-foreground line-clamp-2 leading-relaxed">
            {w.description || ""}
          </p>
        </button>
      ))}
    </div>
  );
}

/** 地址存本地，构建期没有 window，回退默认值 */
function storedBase(): string {
  if (typeof window === "undefined") return DEFAULT_BASE;
  const saved = window.localStorage.getItem(BASE_KEY)?.trim();
  return saved || DEFAULT_BASE;
}

export default function ProjectionsPage() {
  const { t } = useI18n();
  const { instanceDir } = useInstancePath();

  const [baseUrl, setBaseUrl] = useState(storedBase);
  const [draftUrl, setDraftUrl] = useState(storedBase);
  const [online, setOnline] = useState<boolean | null>(null);
  const [version, setVersion] = useState("");
  const [starting, setStarting] = useState(false);

  const [q, setQ] = useState("");
  const [source, setSource] = useState("");
  const [sort, setSort] = useState("");
  const [page, setPage] = useState(1);

  const [items, setItems] = useState<Item[]>([]);
  const [total, setTotal] = useState<number | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const [sources, setSources] = useState<SourceInfo[]>([]);
  const [covers, setCovers] = useState<Record<string, string>>({});
  const [tasks, setTasks] = useState<Record<string, { taskId: number; percent: number }>>({});
  const [notice, setNotice] = useState<string | null>(null);

  const reqId = useRef(0);
  const [tick, setTick] = useState(0);

  // 投影 / wiki 两个 tab
  const [mode, setMode] = useState<"items" | "wiki">("items");
  const [wItems, setWItems] = useState<WikiEntry[]>([]);
  const [wLoading, setWLoading] = useState(false);
  const [wErr, setWErr] = useState<string | null>(null);
  const [wDetail, setWDetail] = useState<WikiEntry | null>(null);
  const [wTick, setWTick] = useState(0);


  const saveDir = useMemo(
    () => (instanceDir ? `${instanceDir}/schematics` : null),
    [instanceDir]
  );

  // 地址存本地，下次进来还用这个
  const applyBaseUrl = useCallback((url: string) => {
    const next = url.trim() || DEFAULT_BASE;
    window.localStorage.setItem(BASE_KEY, next);
    setBaseUrl(next);
    setDraftUrl(next);
    setCovers({});
    setPage(1);
  }, []);

  // 首屏先探活，再拉列表
  const checkHealth = useCallback(async () => {
    try {
      const h = inTauri
        ? await invoke<Health>("redapi_health", { baseUrl })
        : ((await fetch(`${baseUrl}/v1/health`).then((r) => {
            if (!r.ok) throw new Error(`${r.status}`);
            return r.json();
          })) as Health);
      setOnline(h.ok);
      setVersion(h.version);
      const s = inTauri
        ? await invoke<SourceInfo[]>("redapi_sources", { baseUrl })
        : ((await fetch(`${baseUrl}/v1/sources`).then((r) => {
            if (!r.ok) throw new Error(`${r.status}`);
            return r.json();
          })) as SourceInfo[]);
      setSources(s);
      return true;
    } catch {
      setOnline(false);
      return false;
    }
  }, [baseUrl]);

  useEffect(() => {
    let off = false;
    (async () => {
      const ok = await checkHealth();
      if (off || ok) return;
    })();
    return () => {
      off = true;
    };
  }, [checkHealth]);

  // 拉起本地服务：找启动器同目录的 redapi.exe，或者用上次记住的路径
  const startService = useCallback(async () => {
    setStarting(true);
    setErr(null);
    try {
      const exePath = window.localStorage.getItem(EXE_KEY);
      await invoke<string>("redapi_start_service", { exePath, baseUrl });
      await checkHealth();
    } catch (e) {
      setErr(String(e));
    } finally {
      setStarting(false);
    }
  }, [baseUrl, checkHealth]);

  const pickAndStart = useCallback(async () => {
    const picked = await open({
      multiple: false,
      filters: [{ name: "redapi", extensions: ["exe"] }],
    });
    if (typeof picked !== "string") return;
    window.localStorage.setItem(EXE_KEY, picked);
    await startService();
  }, [startService]);

  // 条件一变就重新拉，旧请求用 id 丢掉
  useEffect(() => {
    if (online !== true) return;
    const id = ++reqId.current;
    let cancelled = false;
    (async () => {
      setLoading(true);
      setErr(null);
      try {
        let p: Page;
        if (inTauri) {
          p = await invoke<Page>("redapi_search", {
            baseUrl,
            q,
            source,
            sort,
            page,
            limit: PAGE_SIZE,
          });
        } else {
          const qs = new URLSearchParams({ page: String(page), limit: String(PAGE_SIZE) });
          if (q.trim()) qs.set("q", q.trim());
          if (source) qs.set("source", source);
          if (sort) qs.set("sort", sort);
          const r = await fetch(`${baseUrl}/v1/items?${qs}`);
          if (!r.ok) throw new Error(`${r.status} ${await r.text()}`);
          p = (await r.json()) as Page;
        }
        if (cancelled || id !== reqId.current) return;
        setItems(dropWiki(p.items || []));
        setTotal(p.total ?? null);
        setHasMore(!!p.has_more);
      } catch (e) {
        if (cancelled || id !== reqId.current) return;
        setItems([]);
        setErr(String(e));
        setOnline(false);
      } finally {
        if (!cancelled && id === reqId.current) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [online, baseUrl, q, source, sort, page, tick]);

  // 封面走本地命令转 data URL，绕开站点跨域和 CSP
  useEffect(() => {
    const missing = items.filter((it) => !covers[it.uid]).map((it) => it.uid);
    if (missing.length === 0) return;
    let cancelled = false;
    let cursor = 0;

    const worker = async () => {
      while (!cancelled && cursor < missing.length) {
        const uid = missing[cursor++];
        try {
          if (inTauri) {
            const data = await invoke<string>("redapi_preview", { baseUrl, uid, index: 0 });
            if (!cancelled) setCovers((prev) => ({ ...prev, [uid]: data }));
          } else {
            const r = await fetch(
              `${baseUrl}/v1/items/${encodeURIComponent(uid)}/preview?index=0`
            );
            if (!r.ok) throw new Error(`${r.status}`);
            const blob = await r.blob();
            if (!cancelled) {
              setCovers((prev) => ({ ...prev, [uid]: URL.createObjectURL(blob) }));
            }
          }
        } catch {
          if (!cancelled) setCovers((prev) => ({ ...prev, [uid]: "" }));
        }
      }
    };
    Promise.all(Array.from({ length: COVER_CONCURRENCY }, worker));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items, baseUrl]);

  // 下载进度
  useEffect(() => {
    const un1 = listen<{ task_id: number; percent: number }>(
      "redapi-download-progress",
      (e) => {
        const { task_id, percent } = e.payload;
        setTasks((prev) => {
          const next = { ...prev };
          for (const [uid, task] of Object.entries(next)) {
            if (task.taskId === task_id) next[uid] = { ...task, percent };
          }
          return next;
        });
      }
    );
    const un2 = listen<{ task_id: number; path: string; error?: string | null }>(
      "redapi-download-finished",
      (e) => {
        const { task_id, path, error } = e.payload;
        let failedUid: string | null = null;
        setTasks((prev) => {
          const next = { ...prev };
          for (const [uid, task] of Object.entries(next)) {
            if (task.taskId === task_id) {
              if (error) failedUid = uid;
              delete next[uid];
            }
          }
          return next;
        });
        if (error) {
          // 付费/无附件的条目从接口下不下来，直接送原站
          const it = items.find((x) => x.uid === failedUid);
          setNotice(t("tools.projections.needSource"));
          if (it?.page_url) openUrl(it.page_url);
          return;
        }
        setNotice(`${t("tools.projections.saved")}: ${path}`);
      }
    );
    return () => {
      un1.then((f) => f()).catch(() => {});
      un2.then((f) => f()).catch(() => {});
    };
  }, [t, items]);

  const doDownload = useCallback(
    async (it: Item) => {
      const dlUrl = `${baseUrl}/v1/items/${encodeURIComponent(it.uid)}/download`;

      // 浏览器里没法写实例目录：先探一下能不能下，下不了就送原站
      if (!inTauri) {
        try {
          const r = await fetch(dlUrl);
          if (!r.ok) throw new Error(`${r.status}`);
          const blob = await r.blob();
          const a = document.createElement("a");
          a.href = URL.createObjectURL(blob);
          a.download = nameOf(it);
          a.click();
          URL.revokeObjectURL(a.href);
        } catch {
          setNotice(t("tools.projections.needSource"));
          openUrl(it.page_url || "");
        }
        return;
      }
      if (!saveDir) {
        setNotice(t("tools.projections.needInstance"));
        return;
      }
      try {
        const taskId = await invoke<number>("redapi_download", {
          baseUrl,
          uid: it.uid,
          saveDir,
          fileName: nameOf(it),
        });
        setTasks((prev) => ({ ...prev, [it.uid]: { taskId, percent: 0 } }));
        setNotice(null);
      } catch (e) {
        setNotice(String(e));
      }
    },
    [baseUrl, saveDir, t]
  );

  const openSource = useCallback((it: Item) => {
    openUrl(it.page_url || it.cover_url || "");
  }, []);

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (mode === "wiki") {
      setWTick((v) => v + 1);
      return;
    }
    setPage(1);
    setTick((v) => v + 1);
  };


  // wiki 列表：进 tab 或改关键词时拉一次
  useEffect(() => {
    if (mode !== "wiki" || online !== true) return;
    let cancelled = false;
    (async () => {
      setWLoading(true);
      setWErr(null);
      try {
        let list: WikiEntry[];
        if (inTauri) {
          const p = await invoke<{ items: WikiEntry[] }>("redapi_wiki", {
            baseUrl,
            q,
            page: 1,
            limit: 40,
          });
          list = p.items || [];
        } else {
          const qs = new URLSearchParams({ page: "1", limit: "40" });
          if (q.trim()) qs.set("q", q.trim());
          const r = await fetch(`${baseUrl}/v1/wiki/articles?${qs}`);
          if (!r.ok) throw new Error(`${r.status}`);
          list = ((await r.json()) as { items: WikiEntry[] }).items || [];
        }
        if (!cancelled) setWItems(list);
      } catch (e) {
        if (!cancelled) {
          setWItems([]);
          setWErr(String(e));
        }
      } finally {
        if (!cancelled) setWLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [mode, online, baseUrl, q, wTick]);

  const openWiki = useCallback(
    async (id: string) => {
      try {
        const d = inTauri
          ? await invoke<WikiEntry>("redapi_wiki_article", { baseUrl, id })
          : await fetch(`${baseUrl}/v1/wiki/articles/${encodeURIComponent(id)}`).then((r) =>
              r.json()
            );
        setWDetail(d);
      } catch (e) {
        setWErr(String(e));
      }
    },
    [baseUrl]
  );
  const dimText = (it: Item) => {
    const d = it.dim;
    if (!d || d.x == null || d.y == null || d.z == null) return null;
    return `${d.x}×${d.y}×${d.z}`;
  };

  return (
    <div className="flex flex-col h-full bg-background overflow-hidden">
      <div className="shrink-0 border-b border-border p-4">
        <div className="flex items-center gap-3">
          <div className="flex size-9 items-center justify-center rounded-xl bg-rose-500/10">
            <Box className="size-5 text-rose-500" />
          </div>
          <div className="min-w-0 flex-1">
            <h1 className="text-lg font-semibold leading-none">{t("tools.projections.title")}</h1>
            <p className="mt-1 text-xs text-muted-foreground">{t("tools.projections.subtitle")}</p>
          </div>
          <div className="flex items-center gap-1 rounded-lg border border-border p-0.5">
            {(
              [
                ["items", t("tools.projections.tabItems")],
                ["wiki", t("tools.projections.tabWiki")],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                onClick={() => setMode(key)}
                className={`px-2.5 py-1 text-xs rounded-md transition-colors ${
                  mode === key
                    ? "bg-primary/10 text-primary font-medium"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                {label}
              </button>
            ))}
          </div>          {online === true && (
            <Badge variant="outline" className="text-[10px] font-mono">
              v{version || "?"} · {sources.length}
            </Badge>
          )}
        </div>

        <form onSubmit={submit} className="mt-3 flex flex-wrap items-center gap-2">
          <div className="relative flex-1 min-w-[200px]">
            <Search className="absolute left-2.5 top-1/2 -translate-y-1/2 size-3.5 text-muted-foreground" />
            <Input
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder={t("tools.projections.searchPlaceholder")}
              className="h-9 pl-8 text-sm"
            />
          </div>
          <select
            value={source}
            onChange={(e) => {
              setSource(e.target.value);
              setPage(1);
            }}
            className="h-9 rounded-md border border-border bg-background px-2 text-xs"
          >
            <option value="">{t("tools.projections.allSources")}</option>
            {sources.filter((s) => !WIKI_SOURCES.includes(s.id)).map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
          <select
            value={sort}
            onChange={(e) => {
              setSort(e.target.value);
              setPage(1);
            }}
            className="h-9 rounded-md border border-border bg-background px-2 text-xs"
          >
            {SORTS.map((s) => (
              <option key={s.value} value={s.value}>
                {t(s.key)}
              </option>
            ))}
          </select>
          <Button type="submit" size="sm" className="h-9" disabled={loading}>
            {loading ? <Loader2 className="size-3.5 animate-spin" /> : <Search className="size-3.5" />}
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="h-9"
            onClick={() => setTick((v) => v + 1)}
            disabled={loading || online === false}
          >
            <RefreshCw className={`size-3.5 ${loading ? "animate-spin" : ""}`} />
          </Button>
        </form>
      </div>

      <div className="flex-1 overflow-y-auto p-4">
        {mode === "wiki" && (
          <WikiPanel
            items={wItems}
            loading={wLoading}
            err={wErr}
            detail={wDetail}
            onOpen={openWiki}
            onClose={() => setWDetail(null)}
            onSource={openUrl}
            empty={t("tools.projections.empty")}
          />
        )}
        <div className={mode === "wiki" ? "hidden" : undefined}>

        {online === false ? (
          <div className="max-w-lg mx-auto mt-16 rounded-2xl border border-dashed border-border p-6 space-y-3">
            <div className="flex items-center gap-2 font-medium text-sm">
              <Server className="size-4 text-rose-500" />
              {t("tools.projections.offline")}
            </div>
            <p className="text-xs text-muted-foreground leading-relaxed">
              {t("tools.projections.offlineHint")}
            </p>
            <pre className="rounded-lg bg-muted px-3 py-2 text-[11px] font-mono overflow-x-auto">
              {t("tools.projections.startCommand")}
            </pre>
            <div className="flex items-center gap-2">
              <Button
                size="sm"
                className="h-8 gap-1.5"
                onClick={startService}
                disabled={starting}
              >
                {starting ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <Server className="size-3.5" />
                )}
                {t("tools.projections.startService")}
              </Button>
              <Button
                size="sm"
                variant="outline"
                className="h-8"
                onClick={pickAndStart}
                disabled={starting}
              >
                {t("tools.projections.pickExe")}
              </Button>
            </div>
            <div className="flex items-center gap-2">
              <Input
                value={draftUrl}
                onChange={(e) => setDraftUrl(e.target.value)}
                placeholder={t("tools.projections.baseUrl")}
                className="h-8 text-xs font-mono"
                suppressHydrationWarning
              />
              <Button size="sm" className="h-8" onClick={() => applyBaseUrl(draftUrl)}>
                {t("tools.projections.connect")}
              </Button>
            </div>
            {err && (
              <p className="text-[11px] text-muted-foreground font-mono break-all">{err}</p>
            )}
          </div>
        ) : loading && items.length === 0 ? (
          <div className="py-20 flex items-center justify-center gap-2 text-xs text-muted-foreground">
            <Loader2 className="size-4 animate-spin" />
            {t("common.loading")}
          </div>
        ) : items.length === 0 ? (
          <div className="py-20 text-center text-xs text-muted-foreground">
            {t("tools.projections.empty")}
          </div>
        ) : (
          <>
            <div className="grid grid-cols-2 md:grid-cols-3 xl:grid-cols-4 gap-3">
              {items.map((it) => {
                const cover = covers[it.uid];
                const task = tasks[it.uid];
                return (
                  <div
                    key={it.uid}
                    className="rounded-xl border border-border bg-card overflow-hidden flex flex-col"
                  >
                    <div className="relative aspect-video bg-muted">
                      {it.cover_url ? (
                        // eslint-disable-next-line @next/next/no-img-element
                        <img
                          src={it.cover_url}
                          alt={it.title}
                          loading="lazy"
                          className="size-full object-cover"
                        />
                      ) : cover ? (
                        // eslint-disable-next-line @next/next/no-img-element
                        <img src={cover} alt={it.title} className="size-full object-cover" />
                      ) : (
                        <div className="size-full flex items-center justify-center text-[10px] text-muted-foreground">
                          {cover === "" ? t("tools.projections.noCover") : null}
                        </div>
                      )}
                      <Badge
                        variant="outline"
                        className="absolute left-1.5 top-1.5 text-[9px] bg-background/80 backdrop-blur"
                      >
                        {it.source}
                      </Badge>
                    </div>
                    <div className="p-2.5 flex-1 flex flex-col gap-1">
                      <div className="text-xs font-medium line-clamp-2 leading-snug">{it.title}</div>
                      <div className="text-[10px] text-muted-foreground flex flex-wrap items-center gap-x-2 gap-y-0.5">
                        {dimText(it) && <span>{dimText(it)}</span>}
                        {it.block_count ? (
                          <span>
                            {it.block_count} {t("tools.projections.blocks")}
                          </span>
                        ) : null}
                        {it.game_version && <span>{it.game_version}</span>}
                        {fmtSize(it.file_size) && <span>{fmtSize(it.file_size)}</span>}
                      </div>
                      {it.author && (
                        <div className="text-[10px] text-muted-foreground truncate">{it.author}</div>
                      )}
                      <div className="mt-auto pt-1.5 flex items-center gap-1.5">
                        <Button
                          size="sm"
                          className="h-7 flex-1 text-[11px] gap-1"
                          disabled={!!task}
                          onClick={() => doDownload(it)}
                        >
                          {task ? (
                            <>
                              <Loader2 className="size-3 animate-spin" />
                              {Math.round(task.percent)}%
                            </>
                          ) : (
                            <>
                              <Download className="size-3" />
                              {t("tools.projections.download")}
                            </>
                          )}
                        </Button>
                        <Button
                          size="sm"
                          variant="outline"
                          className="h-7 px-2"
                          onClick={() => openSource(it)}
                        >
                          <ExternalLink className="size-3" />
                        </Button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>

            <div className="mt-4 flex items-center justify-between text-xs text-muted-foreground">
              <span>
                {total != null ? `${total} · ` : ""}
                {page}
              </span>
              <div className="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7"
                  disabled={page <= 1 || loading}
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                >
                  <ArrowLeft className="size-3" />
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7"
                  disabled={!hasMore || loading}
                  onClick={() => setPage((p) => p + 1)}
                >
                  <ArrowLeft className="size-3 rotate-180" />
                </Button>
              </div>
            </div>
          </>
        )}


        </div>

        {notice && (
          <div className="mt-4 text-[11px] text-muted-foreground font-mono break-all">{notice}</div>
        )}
      </div>
    </div>
  );
}
