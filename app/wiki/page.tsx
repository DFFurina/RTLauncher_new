"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowLeft,
  BookOpen,
  ChevronRight,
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
import { isTauriRuntime } from "@/lib/tauri-runtime";

interface WikiEntry {
  id: string;
  uid?: string;
  title: string;
  description?: string;
  category?: string | null;
  category_id?: string | null;
  page_url?: string | null;
}

interface WikiCategory {
  id: string;
  name: string;
  count?: number | null;
}

interface WikiPage {
  items: WikiEntry[];
  total?: number | null;
}

const BASE_KEY = "redapi.baseUrl";
const DEFAULT_BASE = "http://127.0.0.1:8787";
const PAGE_SIZE = 40;

const inTauri = typeof window !== "undefined" && isTauriRuntime();

function storedBase(): string {
  if (typeof window === "undefined") return DEFAULT_BASE;
  const saved = window.localStorage.getItem(BASE_KEY)?.trim();
  return saved || DEFAULT_BASE;
}

function openUrl(url: string) {
  if (!url) return;
  if (inTauri) invoke("open_external", { url }).catch(() => {});
  else window.open(url, "_blank");
}

export default function WikiPage() {
  const { t } = useI18n();

  const [baseUrl] = useState(storedBase);
  const [online, setOnline] = useState<boolean | null>(null);
  const [q, setQ] = useState("");
  const [draft, setDraft] = useState("");
  const [cat, setCat] = useState("");
  const [cats, setCats] = useState<WikiCategory[]>([]);
  const [items, setItems] = useState<WikiEntry[]>([]);
  const [detail, setDetail] = useState<WikiEntry | null>(null);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  // 关键词 / 分类 / 刷新一变就重新拉
  useEffect(() => {
    if (online !== true) return;
    let cancelled = false;
    (async () => {
      setLoading(true);
      setErr(null);
      try {
        let list: WikiEntry[];
        if (inTauri) {
          const p = await invoke<WikiPage>("redapi_wiki", {
            baseUrl,
            q,
            category: cat,
            page: 1,
            limit: PAGE_SIZE,
          });
          list = p.items || [];
        } else {
          const qs = new URLSearchParams({ page: "1", limit: String(PAGE_SIZE) });
          if (q.trim()) qs.set("q", q.trim());
          if (cat) qs.set("category", cat);
          const r = await fetch(`${baseUrl}/v1/wiki/articles?${qs}`);
          if (!r.ok) throw new Error(`${r.status}`);
          list = ((await r.json()) as WikiPage).items || [];
        }
        if (!cancelled) setItems(list);
      } catch (e) {
        if (!cancelled) {
          setItems([]);
          setErr(String(e));
          setOnline(false);
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [online, baseUrl, q, cat, tick]);

  // 首次探活，顺便拿分类
  useEffect(() => {
    let off = false;
    (async () => {
      try {
        const h = inTauri
          ? await invoke<{ ok: boolean }>("redapi_health", { baseUrl })
          : await fetch(`${baseUrl}/v1/health`).then((r) => r.json());
        if (off || !h.ok) return;
        setOnline(true);
        const c: WikiCategory[] = inTauri
          ? await invoke<WikiCategory[]>("redapi_categories", { baseUrl, source: "konata" })
          : await fetch(`${baseUrl}/v1/wiki/categories`).then((r) => r.json());
        if (!off) setCats(c || []);
      } catch {
        if (!off) setOnline(false);
      }
    })();
    return () => {
      off = true;
    };
  }, [baseUrl]);

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    setQ(draft);
    setTick((v) => v + 1);
  };

  const open = useCallback(
    async (id: string) => {
      try {
        const d = inTauri
          ? await invoke<WikiEntry>("redapi_wiki_article", { baseUrl, id })
          : await fetch(`${baseUrl}/v1/wiki/articles/${encodeURIComponent(id)}`).then((r) =>
              r.json()
            );
        setDetail(d);
      } catch (e) {
        setErr(String(e));
      }
    },
    [baseUrl]
  );

  const current = useMemo(
    () => (detail ? items.find((x) => x.id === detail.id) ?? detail : null),
    [detail, items]
  );

  return (
    <div className="flex flex-col h-full bg-background overflow-hidden">
      <div className="shrink-0 border-b border-border p-4">
        <div className="flex items-center gap-3">
          <div className="flex size-9 items-center justify-center rounded-xl bg-sky-500/10">
            <BookOpen className="size-5 text-sky-500" />
          </div>
          <div className="min-w-0 flex-1">
            <h1 className="text-lg font-semibold leading-none">{t("wiki.title")}</h1>
            <p className="mt-1 text-xs text-muted-foreground">{t("wiki.subtitle")}</p>
          </div>
          {online === true && (
            <Badge variant="outline" className="text-[10px] font-mono">
              konata
            </Badge>
          )}
        </div>

        <form onSubmit={submit} className="mt-3 flex flex-wrap items-center gap-2">
          <div className="relative flex-1 min-w-[200px]">
            <Search className="absolute left-2.5 top-1/2 -translate-y-1/2 size-3.5 text-muted-foreground" />
            <Input
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder={t("wiki.searchPlaceholder")}
              className="h-9 pl-8 text-sm"
            />
          </div>
          <select
            value={cat}
            onChange={(e) => {
              setCat(e.target.value);
              setTick((v) => v + 1);
            }}
            className="h-9 rounded-md border border-border bg-background px-2 text-xs"
          >
            <option value="">{t("wiki.allCategories")}</option>
            {cats.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
                {c.count ? ` (${c.count})` : ""}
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
        {online === false ? (
          <div className="max-w-lg mx-auto mt-16 rounded-2xl border border-dashed border-border p-6 space-y-2">
            <div className="flex items-center gap-2 font-medium text-sm">
              <Server className="size-4 text-rose-500" />
              {t("tools.projections.offline")}
            </div>
            <p className="text-xs text-muted-foreground">{t("wiki.offlineHint")}</p>
          </div>
        ) : current ? (
          <div className="max-w-2xl mx-auto space-y-3">
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                className="h-7 gap-1"
                onClick={() => setDetail(null)}
              >
                <ArrowLeft className="size-3.5" />
                {t("wiki.title")}
              </Button>
              {current.page_url && (
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 gap-1"
                  onClick={() => openUrl(current.page_url || "")}
                >
                  <ExternalLink className="size-3" />
                  {t("wiki.source")}
                </Button>
              )}
            </div>
            <div className="rounded-xl border border-border bg-card p-4 space-y-2">
              <h2 className="text-base font-semibold">{current.title}</h2>
              {current.category && (
                <Badge variant="outline" className="text-[10px]">
                  {current.category}
                </Badge>
              )}
              <p className="text-xs leading-relaxed whitespace-pre-wrap text-muted-foreground">
                {current.description || ""}
              </p>
            </div>
          </div>
        ) : loading && items.length === 0 ? (
          <div className="py-20 flex items-center justify-center gap-2 text-xs text-muted-foreground">
            <Loader2 className="size-4 animate-spin" />
            {t("common.loading")}
          </div>
        ) : items.length === 0 ? (
          <div className="py-20 text-center text-xs text-muted-foreground">
            {err || t("wiki.empty")}
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
            {items.map((w) => (
              <button
                key={w.id}
                onClick={() => open(w.id)}
                className="text-left rounded-xl border border-border bg-card p-3 hover:border-primary/40 transition-colors group"
              >
                <div className="flex items-center gap-2">
                  <span className="text-sm font-medium truncate">{w.title}</span>
                  {w.category && (
                    <Badge variant="outline" className="text-[9px] shrink-0">
                      {w.category}
                    </Badge>
                  )}
                  <ChevronRight className="size-3.5 ml-auto shrink-0 text-muted-foreground opacity-0 group-hover:opacity-100 transition-opacity" />
                </div>
                <p className="mt-1 text-[11px] text-muted-foreground line-clamp-2 leading-relaxed">
                  {w.description || ""}
                </p>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
