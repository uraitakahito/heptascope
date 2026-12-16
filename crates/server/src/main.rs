//! hexascope の server を起こす binary（hexascope-server）。
//! - 設定は環境変数（[`hexascope::config`]）。形が違う・待ち受けられないなら、訳を出して起きない。
//! - 記録は stdout だけ（hexascope は data も volume も持たない）。使い方と、読まない設定の知らせは stderr に出す。
//! - 止める合図（SIGTERM・SIGINT）で新しい問い合わせを断り、走っている物を終えてから閉じる。
use std::process::ExitCode;

use hexascope::config::Settings;
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args().len() > 1 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    tracing_subscriber::fmt().with_ansi(false).init();
    match serve().await {
        Ok(()) => {
            tracing::info!("hexascope stopped");
            ExitCode::SUCCESS
        }
        Err(e) => {
            tracing::error!("hexascope: {e}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "使い方: hexascope-server（環境変数 HEXASCOPE_LISTEN・HEXASCOPE_SOURCES・HEXASCOPE_DEFAULT_SOURCE で起きる）";

// check-wording: off（前の版の設定の名は、そのまま書く）
/// 前の版が読み、今は読まない設定の名と、その訳（読まなくなった版と、代わり）。
const UNREAD: [(&str, &str); 4] = [
    ("HEXASCOPE_CASTLIST_URL", SOURCES_SINCE),
    ("HEXASCOPE_CASTLIST_GLOSSARY_URL", SOURCES_SINCE),
    ("HEXASCOPE_CASTLIST_LINKS", SOURCES_SINCE),
    (
        "HEXASCOPE_AGENT_DOCS_URL",
        "0.34.0 から。値の解説は、データソースが列の valueNotes に書いた物を出す",
    ),
];
// check-wording: on

const SOURCES_SINCE: &str = "0.32.0 から。データソースは HEXASCOPE_SOURCES に書く";

/// 起きて、止める合図まで受け続ける。
async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    // 前の版が読んだ名が環境に残っていれば、読まないことを 1 行ずつ知らせる（起きるのは止めない）。
    for (name, why) in UNREAD {
        if std::env::var_os(name).is_some() {
            eprintln!("{name} は読まない（{why}）");
        }
    }
    // container の中では PID 1 になる。PID 1 は、受け口を作らないと止める合図を無視する。
    // 合図が来たら新しい問い合わせを断り、走っている物を終えてから閉じる。
    // 受け口は、待ち受ける前に作る。起きた行を見てすぐ合図を送る物（試験など）の合図も、受けてから閉じる（受け口の無い
    // 間に来ると、合図の既定のとおり殺される。pagetray の t-x36a・t-q4kd）。待ち受ける間に来た合図は、待ち受けた後に受けて、すぐ閉じる。
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    let listener = tokio::net::TcpListener::bind(&settings.listen)
        .await
        .map_err(|e| {
            format!(
                "HEXASCOPE_LISTEN（{}）で待ち受けられない: {e}",
                settings.listen
            )
        })?;
    // 待ち受けた所を出す（port を 0 にして空いた port を取らせた時も、取れた port が読める）。
    // データソースは、名を書いた順に出す（聞く先は出さない）。送る Host を替えた物だけ、`名(host=<字>)` と添える。
    let sources: Vec<String> = settings
        .sources
        .iter()
        .map(|s| {
            if s.host == s.authority {
                s.name.clone()
            } else {
                format!("{}(host={})", s.name, s.host)
            }
        })
        .collect();
    tracing::info!(
        "hexascope {} listen={} sources={} default={}",
        env!("CARGO_PKG_VERSION"),
        listener.local_addr()?,
        sources.join(","),
        settings.default_source,
    );
    axum::serve(listener, hexascope::app(&settings))
        .with_graceful_shutdown(async move {
            let name = tokio::select! {
                _ = term.recv() => "SIGTERM",
                _ = int.recv() => "SIGINT",
            };
            tracing::info!("signal {name}");
        })
        .await?;
    Ok(())
}
