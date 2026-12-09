//! Turns an analysis into what the result page shows.
use crate::safety::Reason;
use crate::scan::{Analysis, MIN_DUPE, MIN_GAIN};
use crate::fmt_bytes;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;

const MAX_ITEMS: usize = 200;

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub path: String,
    pub size: u64,
    pub saving: u64,
    pub note: String,
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Tried {
    pub label: String,
    pub detail: String,
    pub ok: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct MethodReport {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub enabled: bool,
    pub saving: u64,
    pub count: u64,
    pub tried: Vec<Tried>,
    pub items: Vec<Item>,
    pub more: u64,
    pub apply_label: &'static str,
    pub undo_note: &'static str,
    /// Asked in a confirm dialog before applying (deleting for good).
    pub confirm: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExRow {
    pub method: &'static str,
    pub method_label: &'static str,
    pub reason: Reason,
    pub label: &'static str,
    pub protective: bool,
    pub count: u64,
    pub bytes: u64,
    pub examples: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct NotOffered {
    pub title: &'static str,
    pub gain: &'static str,
    pub reason: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub files: u64,
    pub bytes: u64,
    pub elapsed_ms: u64,
    pub saving: u64,
    pub scopes: Vec<String>,
    pub methods: Vec<MethodReport>,
    pub excluded: Vec<ExRow>,
    pub not_offered: Vec<NotOffered>,
}

fn method_label(id: &str) -> &'static str {
    match id {
        "cleanup" => "정리",
        "dupes" => "중복",
        "wof" => "투명 압축",
        "png" => "PNG",
        _ => "전체",
    }
}

fn pct(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

fn top(mut items: Vec<Item>) -> (Vec<Item>, u64) {
    items.sort_by(|a, b| b.saving.cmp(&a.saving).then_with(|| a.path.cmp(&b.path)));
    let more = items.len().saturating_sub(MAX_ITEMS) as u64;
    items.truncate(MAX_ITEMS);
    (items, more)
}

pub const NOT_OFFERED: [NotOffered; 6] = [
    NotOffered {
        title: "JPEG → JPEG XL 바꾸기",
        gain: "사진 약 20%",
        reason: ".jxl을 못 여는 프로그램이 많아요 (사진 보기, 메신저, 웹 업로드).",
    },
    NotOffered {
        title: "영상·음악 다시 인코딩 (AV1·HEVC·Opus)",
        gain: "영상 40~60%",
        reason: "화질·음질이 떨어지고 원본으로 되돌릴 수 없어요.",
    },
    NotOffered {
        title: "중복을 하드링크로 묶기",
        gain: "중복과 같음",
        reason: "한쪽을 고치면 다른 쪽도 같이 바뀌어요. 대신 남는 사본을 휴지통으로 보내요.",
    },
    #[cfg(not(target_os = "macos"))]
    NotOffered {
        title: "NTFS 기본 압축 (LZNT1)",
        gain: "투명 압축보다 적음",
        reason: "덜 줄고, 파일을 고칠 때마다 조각나서 느려져요.",
    },
    #[cfg(target_os = "macos")]
    NotOffered {
        title: "LZFSE·LZVN 압축 (afsctool)",
        gain: "투명 압축과 비슷",
        reason: "macOS에 기본으로 없는 도구가 필요해요. 기본 도구(ditto)가 쓰는 방식만 써요.",
    },
    NotOffered {
        title: "zip·docx·pdf 안쪽 다시 압축",
        gain: "5~20%",
        reason: "파일 형식이 깨지거나 서명이 맞지 않게 될 수 있어요.",
    },
    #[cfg(not(target_os = "macos"))]
    NotOffered {
        title: "Windows 폴더 압축",
        gain: "수 GB",
        reason: "업데이트·부팅 문제가 생길 수 있어요. Windows 자체 기능(compact /compactos)으로만 하세요.",
    },
    #[cfg(target_os = "macos")]
    NotOffered {
        title: "시스템·앱(.app) 압축",
        gain: "수 GB",
        reason: "시스템은 이미 압축되어 있고 잠겨 있어요. 앱 안 파일은 서명된 코드라 건드리지 않아요.",
    },
];

pub fn build(a: &Analysis) -> Report {
    let m = a.methods;
    let mut methods = Vec::new();

    // Cleanup
    {
        let mut kinds: HashMap<&str, (u64, u64)> = HashMap::new();
        let items: Vec<Item> = a
            .clean
            .iter()
            .map(|c| {
                let e = kinds.entry(c.kind.label()).or_default();
                e.0 += 1;
                e.1 += c.size;
                Item {
                    path: c.path.to_string_lossy().into_owned(),
                    size: c.size,
                    saving: c.size,
                    note: format!("{} · 파일 {}개", c.kind.label(), c.files),
                    extra: Vec::new(),
                }
            })
            .collect();
        let mut tried: Vec<Tried> = kinds
            .into_iter()
            .map(|(k, (n, b))| Tried { label: k.into(), detail: format!("{n}곳 · {}", fmt_bytes(b)), ok: true })
            .collect();
        tried.sort_by(|x, y| x.label.cmp(&y.label));
        if tried.is_empty() && m.cleanup {
            tried.push(Tried { label: "찾아본 것".into(), detail: "캐시·빌드 폴더, node_modules, __pycache__, 7일 지난 임시 파일 — 없음".into(), ok: false });
        }
        let saving = a.clean.iter().map(|c| c.size).sum();
        let count = items.len() as u64;
        let (items, more) = top(items);
        methods.push(MethodReport {
            id: "cleanup",
            title: "다시 생기는 폴더 정리",
            desc: "빌드 결과·캐시·임시 파일처럼 지워도 필요할 때 다시 만들어지는 것을 지워요.",
            enabled: m.cleanup,
            saving,
            count,
            tried,
            items,
            more,
            apply_label: "지우기",
            undo_note: "휴지통을 거치지 않고 지워요. 다시 빌드·설치하면 생겨요.",
            confirm: (count > 0).then(|| format!("{}곳, {}를 지웁니다. 휴지통으로 가지 않아요. 다음 빌드·설치 때 다시 만들어집니다.", count, fmt_bytes(saving))),
        });
    }

    // Duplicates
    {
        let items: Vec<Item> = a
            .dupes
            .iter()
            .map(|g| Item {
                path: g.keep.to_string_lossy().into_owned(),
                size: g.size,
                saving: g.size * g.extra.len() as u64,
                note: format!("이 파일은 남기고 사본 {}개를 휴지통으로", g.extra.len()),
                extra: g.extra.iter().take(5).map(|p| p.to_string_lossy().into_owned()).collect(),
            })
            .collect();
        let saving = items.iter().map(|i| i.saving).sum();
        let copies: u64 = a.dupes.iter().map(|g| g.extra.len() as u64).sum();
        let tried = vec![Tried {
            label: format!("{} 넘는 파일 {}개", fmt_bytes(MIN_DUPE), a.dupe_checked),
            detail: format!("크기 → 앞부분 해시 → 전체 해시(BLAKE3)로 비교 · 같은 파일 {}묶음, 남는 사본 {}개", a.dupes.len(), copies),
            ok: !a.dupes.is_empty(),
        }];
        let count = items.len() as u64;
        let (items, more) = top(items);
        methods.push(MethodReport {
            id: "dupes",
            title: "중복 파일",
            desc: "내용이 바이트 하나까지 같은 파일을 찾아 하나만 남겨요. 프로그램 폴더 안은 찾지 않아요.",
            enabled: m.dupes,
            saving,
            count,
            tried: if m.dupes { tried } else { Vec::new() },
            items,
            more,
            apply_label: "사본을 휴지통으로",
            undo_note: "사본은 휴지통으로 가요. 휴지통에서 되살릴 수 있어요.",
            confirm: None,
        });
    }

    // Transparent compression
    {
        let mut dirs: HashMap<PathBuf, (u64, u64, f64, &'static str)> = HashMap::new();
        for c in &a.wof {
            let g = &a.groups[c.group];
            let e = dirs.entry(c.path.parent().map(|p| p.to_path_buf()).unwrap_or_default()).or_insert((0, 0, 0.0, ""));
            e.0 += 1;
            e.1 += c.size;
            e.2 += c.size as f64 * g.ratio;
            e.3 = g.chosen.map(|x| x.name()).unwrap_or("");
        }
        let items: Vec<Item> = dirs
            .into_iter()
            .map(|(d, (n, size, save, algo))| Item {
                path: d.to_string_lossy().into_owned(),
                size,
                saving: save as u64,
                note: format!("파일 {n}개 · {algo}"),
                extra: Vec::new(),
            })
            .collect();
        let saving = a.wof.iter().map(|c| (c.size as f64 * a.groups[c.group].ratio) as u64).sum();
        let mut tried = Vec::new();
        for g in &a.groups {
            if g.tried.is_empty() && g.chosen.is_none() {
                tried.push(Tried {
                    label: format!("{} {}", g.volume, g.group.label()),
                    detail: "표본을 복사하지 못해 시험하지 못했어요 (쓰기 권한이 없는 범위)".into(),
                    ok: false,
                });
                continue;
            }
            let best = g.tried.iter().cloned().fold(None::<(crate::wof::Algo, f64, u64)>, |b, x| match b {
                Some(b) if b.1 >= x.1 => Some(b),
                _ => Some(x),
            });
            let list = g.tried.iter().map(|(al, r, _)| format!("{} {}", al.name(), pct(*r))).collect::<Vec<_>>().join(" · ");
            let tail = match (g.chosen, best) {
                (Some(c), Some(b)) if c != b.0 => format!(" → {} (가장 작은 {}와 {}p 차이라 더 빠른 쪽)", c.name(), b.0.name(), pct(b.1 - g.ratio)),
                (Some(c), _) => format!(" → {}", c.name()),
                (None, _) => format!(" → {} 못 줄여 제외", pct(MIN_GAIN)),
            };
            tried.push(Tried {
                label: format!("{} {} · 표본 {}개 {}", g.volume, g.group.label(), g.sampled, fmt_bytes(g.sample_bytes)),
                detail: format!("{list}{tail}"),
                ok: g.chosen.is_some(),
            });
        }
        let count = a.wof.len() as u64;
        let (items, more) = top(items);
        methods.push(MethodReport {
            id: "wof",
            title: if cfg!(target_os = "macos") { "투명 압축 (APFS)" } else { "투명 압축 (Windows WOF)" },
            desc: "파일을 압축한 채로 그대로 써요. 프로그램·게임도 평소처럼 열리고, 압축 풀기 없이 읽혀요.",
            enabled: m.wof,
            saving,
            count,
            tried,
            items,
            more,
            apply_label: "압축하기",
            undo_note: "기록에서 언제든 압축을 풀 수 있어요. 프로그램이 파일을 새로 쓰면 그 파일은 저절로 풀려요.",
            confirm: None,
        });
    }

    // PNG
    {
        let ratio = a.png_trial.as_ref().map(|t| t.ratio).unwrap_or(0.0);
        let items: Vec<Item> = a
            .png
            .iter()
            .map(|c| Item {
                path: c.path.to_string_lossy().into_owned(),
                size: c.size,
                saving: (c.size as f64 * ratio) as u64,
                note: "화질 그대로, 압축만 다시".into(),
                extra: Vec::new(),
            })
            .collect();
        let saving = items.iter().map(|i| i.saving).sum();
        let tried = match &a.png_trial {
            Some(t) => vec![Tried {
                label: format!("표본 {}개 {}", t.sampled, fmt_bytes(t.before)),
                detail: format!("oxipng 무손실 → {} ({} 줄어듦)", fmt_bytes(t.after), pct(t.ratio)),
                ok: t.ratio >= 0.02,
            }],
            None => Vec::new(),
        };
        let count = items.len() as u64;
        let (items, more) = top(items);
        methods.push(MethodReport {
            id: "png",
            title: "PNG 무손실 최적화",
            desc: "픽셀은 하나도 안 바꾸고 PNG 압축만 더 세게 다시 해요. 3% 넘게 줄어든 파일만 바꿔요.",
            enabled: m.png,
            saving,
            count,
            tried,
            items,
            more,
            apply_label: "최적화하기",
            undo_note: "원본은 휴지통으로 가요. 휴지통에서 되살릴 수 있어요.",
            confirm: None,
        });
    }

    let mut excluded: Vec<ExRow> = a
        .excluded
        .iter()
        .map(|((method, reason), e)| ExRow {
            method,
            method_label: method_label(method),
            reason: *reason,
            label: reason.label(),
            protective: reason.protective(),
            count: e.count,
            bytes: e.bytes,
            examples: e.examples.clone(),
        })
        .collect();
    excluded.sort_by(|x, y| y.protective.cmp(&x.protective).then(y.bytes.cmp(&x.bytes)));

    Report {
        files: a.files,
        bytes: a.bytes,
        elapsed_ms: a.elapsed_ms,
        saving: methods.iter().filter(|m| m.enabled).map(|m| m.saving).sum(),
        scopes: a.scopes.clone(),
        methods,
        excluded,
        not_offered: NOT_OFFERED.to_vec(),
    }
}
