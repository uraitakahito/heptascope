//! 設定（環境変数）。起きる時に 1 度読み、形が違えば起きない。
//!
//! | 名 | 中身 | 既定 |
//! |---|---|---|
//! | `HEPTASCOPE_LISTEN` | 待ち受ける所 | `0.0.0.0:8080` |
//! | `HEPTASCOPE_SOURCES` | データソース（frame をそのまま返す物）の一覧。`名=http://<host>:<port>/<path>` を `,` で並べる | 無い（要る。1 つは書く） |
//! | `HEPTASCOPE_DEFAULT_SOURCE` | 既定のデータソース（`source` の無い問いが読む物。画面は、URL のデータソースも覚えたデータソースも無い人を、このデータソースで開く）の名（`HEPTASCOPE_SOURCES` に在る物）。空の値は書かないのと同じ | 無い（`source` の無い問いは 400。画面は、データソースが 2 つ以上なら選ぶ画面で開く） |
//! | `HEPTASCOPE_SOURCE_HOSTS` | データソースに送る `Host` の字。`名=<host>[:<port>]` を `,` で並べる（名は `HEPTASCOPE_SOURCES` に在る物） | 無い（どのデータソースにも、聞く先の `<host>:<port>` のまま送る） |
//! | `HEPTASCOPE_SOURCE_ALIASES` | データソースの前の名（別名）。`前の名=今の名` を `,` で並べる（今の名は `HEPTASCOPE_SOURCES` に在る物）。画面は、URL の前の名を今の名と読む | 無い（別名は無い） |
//!
//! ここに無い名は読まない。ただし、前の名（`HEXASCOPE_` で始まる物）が 1 つでも在れば、起きない（[`refuse_former`]。
//! 読まずに起きると、書いたはずの設定が黙って効かなくなるため）。
//!
//! データソースの聞く先は、server だけが読む先（画面は読まず、CSP にも書かない）。`http://<host>:<port>` に、
//! パス（英数字と `/`・`-`・`_`・`.`・`~`。段に `.`・`..`・空（`//`）は置かない）を付けてよい形だけを受ける。
//! 送る `Host` は、書かなければ聞く先の `<host>:<port>`。`Host` で名を確かめる先には、`HEPTASCOPE_SOURCE_HOSTS` で、
//! その先が受ける字（例 `127.0.0.1`）を書く。

/// 待ち受ける所の既定（container の中）。
pub const DEFAULT_LISTEN: &str = "0.0.0.0:8080";

/// 読む名の頭と、その後ろ。
const PREFIX: &str = "HEPTASCOPE_";
const NAMES: [&str; 5] = [
    "LISTEN",
    "SOURCES",
    "DEFAULT_SOURCE",
    "SOURCE_HOSTS",
    "SOURCE_ALIASES",
];

/// 前の名の頭（0.34 まで。0.35.0 で [`PREFIX`] に替えた）。
const FORMER_PREFIX: &str = "HEXASCOPE_";

/// 環境変数の名の中に、前の名（[`FORMER_PREFIX`] で始まる物）が在れば、今の名を添えて断る。値は見ず、出さない。
pub fn refuse_former(names: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut found: Vec<String> = names
        .into_iter()
        .filter_map(|name| {
            let rest = name.strip_prefix(FORMER_PREFIX)?;
            Some(if NAMES.contains(&rest) {
                format!("{name} は {PREFIX}{rest} と書く")
            } else {
                format!("{name} は消す")
            })
        })
        .collect();
    if found.is_empty() {
        return Ok(());
    }
    found.sort();
    Err(format!(
        "前の名の設定が残っている（0.35.0 で、名の頭を {FORMER_PREFIX} から {PREFIX} に替えた）: {}",
        found.join("、")
    ))
}

/// 読んだ設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub listen: String,
    /// データソース（`HEPTASCOPE_SOURCES`。書いた順）。1 つは在る。
    pub sources: Vec<Source>,
    /// 既定のデータソース（`source` の無い問いが読む物）の名（`HEPTASCOPE_DEFAULT_SOURCE`。書いた時だけ）。[`Settings::sources`] に
    /// 在る名。無ければ、`source` の無い問いは断る（初めの名を既定にしない）。
    pub default_source: Option<String>,
    /// データソースの前の名（`HEPTASCOPE_SOURCE_ALIASES`。書いた順の `(前の名, 今の名)`）。無ければ空。
    pub aliases: Vec<(String, String)>,
}

/// データソース 1 つ（`HEPTASCOPE_SOURCES` の 1 項目）。frame（`heptascope/1`）をそのまま返す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// 名（英小文字・数字・`-`。英小文字か数字で始まる。frame の `source.name` と同じ決まり）。
    pub name: String,
    /// つなぐ先（`<host>:<port>`）。
    pub authority: String,
    /// 聞くパス（`/` で始まる。書かなければ `/`）。
    pub path: String,
    /// 送る `Host` の字（`HEPTASCOPE_SOURCE_HOSTS`。書かなければ [`Source::authority`] と同じ）。
    pub host: String,
}

impl Source {
    /// 聞く先の URL（記録に書く字）。
    pub fn url(&self) -> String {
        format!("http://{}{}", self.authority, self.path)
    }
}

impl Settings {
    /// 環境変数から読む。形が違うか、前の名が残っていれば、その訳。
    pub fn from_env() -> Result<Self, String> {
        refuse_former(std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned()))?;
        Self::read(|name| std::env::var(name).ok())
    }

    /// 名から値を引く関数で読む（試験は環境変数を使わずに呼ぶ）。空の値は、無いのと同じ。
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| get(name).filter(|v| !v.is_empty());
        let mut sources = get("HEPTASCOPE_SOURCES")
            .map(|value| parse_sources(&value))
            .transpose()?
            .unwrap_or_default();
        if sources.is_empty() {
            return Err(
                "HEPTASCOPE_SOURCES が無い（データソースを 1 つは書く。例 HEPTASCOPE_SOURCES=sales=http://127.0.0.1:9000/frame）"
                    .to_owned(),
            );
        }
        let name = "HEPTASCOPE_DEFAULT_SOURCE";
        let default_source = match get(name) {
            Some(value) if sources.iter().any(|source| source.name == value) => Some(value),
            Some(value) => {
                return Err(format!("{name} の名 {value} は、HEPTASCOPE_SOURCES に無い"));
            }
            None => None,
        };
        if let Some(value) = get("HEPTASCOPE_SOURCE_HOSTS") {
            apply_source_hosts(&mut sources, &value)?;
        }
        Ok(Self {
            listen: get("HEPTASCOPE_LISTEN").unwrap_or_else(|| DEFAULT_LISTEN.to_owned()),
            aliases: get("HEPTASCOPE_SOURCE_ALIASES")
                .map(|value| parse_aliases(&sources, &value))
                .transpose()?
                .unwrap_or_default(),
            sources,
            default_source,
        })
    }
}

/// データソースの一覧（`名=http://<host>:<port>/<path>` を `,` で並べた字）を読む。形が違えば、訳（`HEPTASCOPE_SOURCES` の名から始まる）。
/// 名は frame の `source.name` と同じ決まり（[`heptascope_core::frame::slug`]）で、重ならない。
fn parse_sources(value: &str) -> Result<Vec<Source>, String> {
    const NAME: &str = "HEPTASCOPE_SOURCES";
    let mut sources: Vec<Source> = Vec::new();
    for item in value.split(',') {
        let (name, url) = item
            .split_once('=')
            .filter(|(name, url)| !name.is_empty() && !url.is_empty())
            .ok_or_else(|| {
                format!("{NAME} は 名=http://<host>:<port>/<path> を , で並べた形（{item}）")
            })?;
        if !heptascope_core::frame::slug(name) {
            return Err(format!(
                "{NAME} の名は 英小文字・数字・- だけで、英小文字か数字で始まる（{name}）"
            ));
        }
        if sources.iter().any(|source| source.name == name) {
            return Err(format!("{NAME} の名 {name} が 2 度ある"));
        }
        let (authority, path) = parse_source_url(url).ok_or_else(|| {
            format!(
                "{NAME} の {name} は http://<host>:<port>/<path> の形で、path は無くてよく、英数字と / - _ . ~ だけで、. と .. と空の段（//）が無い（{url}）"
            )
        })?;
        sources.push(Source {
            name: name.to_owned(),
            host: authority.clone(),
            authority,
            path,
        });
    }
    Ok(sources)
}

/// データソースに送る `Host` の字（`名=<host>[:<port>]` を `,` で並べた字）を読み、名の合うデータソースの [`Source::host`] に書く。
/// 名は `HEPTASCOPE_SOURCES` に在る物だけで、重ならない。host は英数字と `.`・`-`、port は書かなくてよく、書くなら 1〜65535。
/// 形が違えば、訳（`HEPTASCOPE_SOURCE_HOSTS` の名から始まる）。
fn apply_source_hosts(sources: &mut [Source], value: &str) -> Result<(), String> {
    const NAME: &str = "HEPTASCOPE_SOURCE_HOSTS";
    let mut seen: Vec<&str> = Vec::new();
    for item in value.split(',') {
        let (name, host) = item
            .split_once('=')
            .filter(|(name, host)| !name.is_empty() && !host.is_empty())
            .ok_or_else(|| format!("{NAME} は 名=<host>[:<port>] を , で並べた形（{item}）"))?;
        if !heptascope_core::frame::slug(name) {
            return Err(format!(
                "{NAME} の名は 英小文字・数字・- だけで、英小文字か数字で始まる（{name}）"
            ));
        }
        if seen.contains(&name) {
            return Err(format!("{NAME} の名 {name} が 2 度ある"));
        }
        seen.push(name);
        let source = sources
            .iter_mut()
            .find(|source| source.name == name)
            .ok_or_else(|| format!("{NAME} の名 {name} は、HEPTASCOPE_SOURCES に無い"))?;
        if !host_or_host_port(host) {
            return Err(format!(
                "{NAME} の {name} は <host>[:<port>] の形で、host は英数字と . - だけ、port は 1〜65535（{host}）"
            ));
        }
        source.host = host.to_owned();
    }
    Ok(())
}

/// データソースの前の名（`前の名=今の名` を `,` で並べた字）を読む。今の名は `HEPTASCOPE_SOURCES` に在る名だけ。前の名は
/// データソースの名の字の決まりで、`HEPTASCOPE_SOURCES` に在る名（今あるデータソースの名）を使えず、重ならず、
/// 今の名にもならない（別名の先を、また別名の元にしない）。形が違えば、訳（`HEPTASCOPE_SOURCE_ALIASES` の名から始まる）。
fn parse_aliases(sources: &[Source], value: &str) -> Result<Vec<(String, String)>, String> {
    const NAME: &str = "HEPTASCOPE_SOURCE_ALIASES";
    let mut aliases: Vec<(String, String)> = Vec::new();
    for item in value.split(',') {
        let (alias, target) = item
            .split_once('=')
            .filter(|(alias, target)| !alias.is_empty() && !target.is_empty())
            .ok_or_else(|| format!("{NAME} は 前の名=今の名 を , で並べた形（{item}）"))?;
        for name in [alias, target] {
            if !heptascope_core::frame::slug(name) {
                return Err(format!(
                    "{NAME} の名は 英小文字・数字・- だけで、英小文字か数字で始まる（{name}）"
                ));
            }
        }
        if sources.iter().any(|source| source.name == alias) {
            return Err(format!(
                "{NAME} の前の名 {alias} は、今あるデータソースの名と重なる"
            ));
        }
        if aliases.iter().any(|(seen, _)| seen == alias) {
            return Err(format!("{NAME} の前の名 {alias} が 2 度ある"));
        }
        if !sources.iter().any(|source| source.name == target) {
            return Err(format!(
                "{NAME} の今の名 {target} は、HEPTASCOPE_SOURCES に無い"
            ));
        }
        aliases.push((alias.to_owned(), target.to_owned()));
    }
    Ok(aliases)
}

/// `<host>` か `<host>:<port>` の形か（host は英数字と `.`・`-`、port は 1〜65535）。
fn host_or_host_port(value: &str) -> bool {
    if value.contains(':') {
        return host_port(value);
    }
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

/// データソースの聞く先 `http://<host>:<port>[/<path>]` を、つなぐ先（`<host>:<port>`）とパス（無ければ `/`）に分ける。
/// host と port は [`host_port`] の決まり。path は英数字と `/`・`-`・`_`・`.`・`~` だけ（`?`・`#`・`%`・空白は受けない）で、
/// 段に `.`・`..`・空（`//`）が無い。
/// 利用者の名（`user@`）は host の字に入らないので、受けない。
fn parse_source_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(at) => rest.split_at(at),
        None => (rest, "/"),
    };
    let chars_ok = path
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~'));
    // 段に `.`・`..`・空（`//`）を置かない（解説の JSON の URL と同じ決まり）。`/` だけのパスと、後ろの `/` 1 つは受ける。
    let inner = &path[1..];
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    let segments_ok = path == "/"
        || (!inner.is_empty() && inner.split('/').all(|seg| !matches!(seg, "" | "." | "..")));
    (host_port(authority) && chars_ok && segments_ok)
        .then(|| (authority.to_owned(), path.to_owned()))
}

/// `<host>:<port>` の形か（host は英数字と `.`・`-`、port は 1〜65535）。
fn host_port(authority: &str) -> bool {
    let Some((host, port)) = authority.rsplit_once(':') else {
        return false;
    };
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    let port_ok =
        port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0);
    host_ok && port_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Result<Settings, String> {
        Settings::read(|name| {
            pairs
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    /// データソースを 1 つだけ書いた設定（ほかの設定を見る試験の土台）。
    const ONE: (&str, &str) = ("HEPTASCOPE_SOURCES", "one=http://one.box:8080/frames");

    const NO_SOURCES: &str = "HEPTASCOPE_SOURCES が無い（データソースを 1 つは書く。例 HEPTASCOPE_SOURCES=sales=http://127.0.0.1:9000/frame）";

    #[test]
    fn データソースだけを書けば_ほかは既定() {
        let settings = read(&[ONE]).unwrap();
        assert_eq!(settings.listen, "0.0.0.0:8080");
        assert_eq!(DEFAULT_LISTEN, "0.0.0.0:8080");
        assert_eq!(settings.default_source, None);
        assert_eq!(settings.aliases, []);
    }

    #[test]
    fn 書いた値を使い_空の値は無いのと同じ() {
        let settings = read(&[("HEPTASCOPE_LISTEN", "127.0.0.1:18814"), ONE]).unwrap();
        assert_eq!(settings.listen, "127.0.0.1:18814");
        assert_eq!(
            read(&[("HEPTASCOPE_LISTEN", ""), ONE]).unwrap().listen,
            "0.0.0.0:8080"
        );
    }

    #[test]
    fn データソースが_1_つも無ければ_書き方を添えて断る() {
        for pairs in [
            &[][..],
            &[("HEPTASCOPE_LISTEN", "127.0.0.1:18814")][..],
            &[("HEPTASCOPE_SOURCES", "")][..],
            // ほかの設定を書いても、データソースの代わりにはならない。
            &[("HEPTASCOPE_DEFAULT_SOURCE", "one")][..],
            &[("HEPTASCOPE_SOURCE_HOSTS", "a=h")][..],
            &[("HEPTASCOPE_SOURCE_ALIASES", "x=a")][..],
        ] {
            assert_eq!(read(pairs).unwrap_err(), NO_SOURCES, "{pairs:?}");
        }
    }

    #[test]
    fn 既定のデータソースは_書かなければ無く_書けばその名() {
        const SOURCES: (&str, &str) = ("HEPTASCOPE_SOURCES", "b=http://h:2,a=http://h:1/x");
        // 書かなければ無い（書いた順の初めの名を既定にしない）。
        assert_eq!(read(&[SOURCES]).unwrap().default_source, None);
        // 空の値は、無いのと同じ。
        assert_eq!(
            read(&[SOURCES, ("HEPTASCOPE_DEFAULT_SOURCE", "")])
                .unwrap()
                .default_source,
            None
        );
        for name in ["a", "b"] {
            let settings = read(&[SOURCES, ("HEPTASCOPE_DEFAULT_SOURCE", name)]).unwrap();
            assert_eq!(settings.default_source.as_deref(), Some(name));
            // 一覧の順は替えない。
            let names: Vec<&str> = settings.sources.iter().map(|s| s.name.as_str()).collect();
            assert_eq!(names, ["b", "a"]);
        }
    }

    #[test]
    fn 既定のデータソースが一覧に無い名なら_名を書いて断る() {
        const SOURCES: (&str, &str) = ("HEPTASCOPE_SOURCES", "a=http://h:1,b=http://h:2");
        // 前の名（別名）も、既定のデータソースには書けない。
        let aliases = ("HEPTASCOPE_SOURCE_ALIASES", "old-a=a");
        for name in ["c", "A", " a", "old-a", "a,b"] {
            assert_eq!(
                read(&[SOURCES, aliases, ("HEPTASCOPE_DEFAULT_SOURCE", name)]).unwrap_err(),
                format!("HEPTASCOPE_DEFAULT_SOURCE の名 {name} は、HEPTASCOPE_SOURCES に無い"),
                "{name}"
            );
        }
    }

    fn source(name: &str, authority: &str, path: &str) -> Source {
        Source {
            name: name.to_owned(),
            authority: authority.to_owned(),
            path: path.to_owned(),
            host: authority.to_owned(),
        }
    }

    #[test]
    fn データソースの一覧は_書いた順の名と聞く先() {
        let settings = read(&[(
            "HEPTASCOPE_SOURCES",
            "ci-runs=http://127.0.0.1:18900/frames/ci,b2=http://Source.box:8080,x=http://localhost:1/a/b-c_d.e~f/,y=http://h:2/.well-known/a..b/",
        )])
        .unwrap();
        assert_eq!(
            settings.sources,
            [
                source("ci-runs", "127.0.0.1:18900", "/frames/ci"),
                // path を書かなければ /。
                source("b2", "Source.box:8080", "/"),
                source("x", "localhost:1", "/a/b-c_d.e~f/"),
                // 字の内の . は、段そのものでなければ受ける。
                source("y", "h:2", "/.well-known/a..b/"),
            ]
        );
        assert_eq!(
            settings.sources[0].url(),
            "http://127.0.0.1:18900/frames/ci"
        );
        assert_eq!(settings.sources[1].url(), "http://Source.box:8080/");
        // 既定を書かなければ、初めの名でも既定にしない。
        assert_eq!(settings.default_source, None);
    }

    #[test]
    fn データソースの一覧の項目の形が違えば_項目を書いて断る() {
        for (value, item) in [
            ("ci", "ci"),
            ("=http://h:1", "=http://h:1"),
            (",", ""),
            ("ci=http://h:1,", ""),
            ("ci=http://h:1,,b=http://h:2", ""),
            ("ci=", "ci="),
        ] {
            assert_eq!(
                read(&[("HEPTASCOPE_SOURCES", value)]).unwrap_err(),
                format!(
                    "HEPTASCOPE_SOURCES は 名=http://<host>:<port>/<path> を , で並べた形（{item}）"
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn データソースの名の字が違えば_名を書いて断る() {
        for name in ["CI", "c_i", "-ci", "c i", "c.i", "名"] {
            assert_eq!(
                read(&[("HEPTASCOPE_SOURCES", &format!("{name}=http://h:1/x"))]).unwrap_err(),
                format!(
                    "HEPTASCOPE_SOURCES の名は 英小文字・数字・- だけで、英小文字か数字で始まる（{name}）"
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn データソースの名が重なれば_断る() {
        assert_eq!(
            read(&[(
                "HEPTASCOPE_SOURCES",
                "a=http://h:1/x,b=http://h:2,a=http://h:3"
            )])
            .unwrap_err(),
            "HEPTASCOPE_SOURCES の名 a が 2 度ある"
        );
    }

    #[test]
    fn データソースの聞く先の形が違えば_名と値を書いて断る() {
        for url in [
            "https://h:1/x",
            "ftp://h:1/x",
            "h:1/x",
            "http://h/x",
            "http://h",
            "http://h:/x",
            "http://h:0/x",
            "http://h:99999/x",
            "http://:1/x",
            "http://h:1/x?y=1",
            "http://h:1/x#a",
            "http://h:1?y",
            "http://u@h:1/x",
            "http://u:p@h:1/x",
            "http://h:1/a b",
            "http://h:1/a%20b",
            "http://h_1:1/x",
            "http://h:1//",
            "http://h:1//x",
            "http://h:1/a//b",
            "http://h:1/.",
            "http://h:1/./x",
            "http://h:1/a/..",
            "http://h:1/a/../b",
            "http://h:1/a/./",
        ] {
            assert_eq!(
                read(&[("HEPTASCOPE_SOURCES", &format!("ci={url}"))]).unwrap_err(),
                format!(
                    "HEPTASCOPE_SOURCES の ci は http://<host>:<port>/<path> の形で、path は無くてよく、英数字と / - _ . ~ だけで、. と .. と空の段（//）が無い（{url}）"
                ),
                "{url}"
            );
        }
    }

    /// [`NAMES`] は、[`Settings::read`] が引く名と同じ（前の名に添える今の名が、読む名からずれないように）。
    #[test]
    fn 前の名に添える今の名は_読む名と同じ() {
        let asked = std::cell::RefCell::new(std::collections::BTreeSet::new());
        Settings::read(|name| {
            asked.borrow_mut().insert(name.to_owned());
            (name == ONE.0).then(|| ONE.1.to_owned())
        })
        .unwrap();
        let names = NAMES.map(|rest| format!("{PREFIX}{rest}"));
        assert_eq!(asked.into_inner(), names.into_iter().collect());
    }

    #[test]
    fn 前の名が_1_つでも在れば_今の名を添えて断る() {
        let refuse = |names: &[&str]| refuse_former(names.iter().map(|n| (*n).to_owned()));
        let head = "前の名の設定が残っている（0.35.0 で、名の頭を HEXASCOPE_ から HEPTASCOPE_ に替えた）: ";
        assert_eq!(refuse(&[]), Ok(()));
        // 今の名・似た名・ほかの名は、断らない。
        assert_eq!(
            refuse(&[
                "PATH",
                "HEPTASCOPE_SOURCES",
                "HEXASCOPE",
                "MY_HEXASCOPE_LISTEN"
            ]),
            Ok(())
        );
        // 今も読む設定は今の名を、もう読まない設定は消すことを、名の順に添える（今の名と並べて書いてあっても断る）。
        assert_eq!(
            refuse(&[
                "HEPTASCOPE_SOURCES",
                "HEXASCOPE_SOURCES",
                "HEXASCOPE_FOUR_KEYS_URL",
                "HEXASCOPE_DEFAULT_SOURCE",
            ]),
            Err(format!(
                "{head}HEXASCOPE_DEFAULT_SOURCE は HEPTASCOPE_DEFAULT_SOURCE と書く、\
                 HEXASCOPE_FOUR_KEYS_URL は消す、HEXASCOPE_SOURCES は HEPTASCOPE_SOURCES と書く"
            ))
        );
        for rest in NAMES {
            assert_eq!(
                refuse(&[&format!("HEXASCOPE_{rest}")]),
                Err(format!(
                    "{head}HEXASCOPE_{rest} は HEPTASCOPE_{rest} と書く"
                ))
            );
        }
    }

    #[test]
    fn 送る_host_は_書かなければ聞く先のままで_書けば名の合うデータソースだけに当たる() {
        const SOURCES: (&str, &str) = (
            "HEPTASCOPE_SOURCES",
            "a=http://source.box:8080/api/frames/x,b=http://h:2",
        );
        let settings = read(&[SOURCES]).unwrap();
        assert_eq!(settings.sources[0].host, "source.box:8080");
        assert_eq!(settings.sources[1].host, "h:2");
        // 空の値は、無いのと同じ。
        let settings = read(&[SOURCES, ("HEPTASCOPE_SOURCE_HOSTS", "")]).unwrap();
        assert_eq!(settings.sources[0].host, "source.box:8080");
        let settings = read(&[SOURCES, ("HEPTASCOPE_SOURCE_HOSTS", "a=127.0.0.1")]).unwrap();
        assert_eq!(settings.sources[0].host, "127.0.0.1");
        // つなぐ先は替えない。
        assert_eq!(settings.sources[0].authority, "source.box:8080");
        assert_eq!(
            settings.sources[0].url(),
            "http://source.box:8080/api/frames/x"
        );
        assert_eq!(settings.sources[1].host, "h:2");
        let settings = read(&[
            SOURCES,
            ("HEPTASCOPE_SOURCE_HOSTS", "b=localhost:65535,a=Other-1.box"),
        ])
        .unwrap();
        assert_eq!(settings.sources[0].host, "Other-1.box");
        assert_eq!(settings.sources[1].host, "localhost:65535");
    }

    #[test]
    fn 送る_host_の形が違えば_訳を書いて断る() {
        const SOURCES: (&str, &str) = ("HEPTASCOPE_SOURCES", "a=http://h:1,b=http://h:2");
        let refused =
            |value: &str| read(&[SOURCES, ("HEPTASCOPE_SOURCE_HOSTS", value)]).unwrap_err();
        for (value, item) in [
            ("a", "a"),
            ("=h", "=h"),
            ("a=", "a="),
            ("a=h,", ""),
            (",", ""),
        ] {
            assert_eq!(
                refused(value),
                format!("HEPTASCOPE_SOURCE_HOSTS は 名=<host>[:<port>] を , で並べた形（{item}）"),
                "{value}"
            );
        }
        assert_eq!(
            refused("a=h,a=g"),
            "HEPTASCOPE_SOURCE_HOSTS の名 a が 2 度ある"
        );
        // 項目の間の空白は、名の字の誤りとして断る（無い名とは言わない）。
        for name in [" b", "A", "-a"] {
            assert_eq!(
                refused(&format!("a=h,{name}=g")),
                format!(
                    "HEPTASCOPE_SOURCE_HOSTS の名は 英小文字・数字・- だけで、英小文字か数字で始まる（{name}）"
                ),
                "{name}"
            );
        }
        assert_eq!(
            refused("c=h"),
            "HEPTASCOPE_SOURCE_HOSTS の名 c は、HEPTASCOPE_SOURCES に無い"
        );
        for host in [
            "h:0", "h:65536", "h:", ":1", "h:x", "h h", "h/x", "u@h", "h_1", "名",
        ] {
            assert_eq!(
                refused(&format!("a={host}")),
                format!(
                    "HEPTASCOPE_SOURCE_HOSTS の a は <host>[:<port>] の形で、host は英数字と . - だけ、port は 1〜65535（{host}）"
                ),
                "{host}"
            );
        }
    }

    #[test]
    fn 前の名は_書かなければ空で_書けば書いた順の前の名と今の名() {
        const SOURCES: (&str, &str) = ("HEPTASCOPE_SOURCES", "a=http://h:1,b=http://h:2");
        assert_eq!(read(&[SOURCES]).unwrap().aliases, []);
        assert_eq!(
            read(&[SOURCES, ("HEPTASCOPE_SOURCE_ALIASES", "")])
                .unwrap()
                .aliases,
            []
        );
        assert_eq!(
            read(&[
                SOURCES,
                ("HEPTASCOPE_SOURCE_ALIASES", "old-a=a,old-b=b,older-a=a")
            ])
            .unwrap()
            .aliases,
            [
                ("old-a".to_owned(), "a".to_owned()),
                ("old-b".to_owned(), "b".to_owned()),
                ("older-a".to_owned(), "a".to_owned()),
            ]
        );
    }

    #[test]
    fn 前の名の形が違えば_訳を書いて断る() {
        const SOURCES: (&str, &str) = ("HEPTASCOPE_SOURCES", "a=http://h:1,b=http://h:2");
        let refused =
            |value: &str| read(&[SOURCES, ("HEPTASCOPE_SOURCE_ALIASES", value)]).unwrap_err();
        for (value, item) in [
            ("x", "x"),
            ("=a", "=a"),
            ("x=", "x="),
            ("x=a,", ""),
            (",", ""),
        ] {
            assert_eq!(
                refused(value),
                format!("HEPTASCOPE_SOURCE_ALIASES は 前の名=今の名 を , で並べた形（{item}）"),
                "{value}"
            );
        }
        for (value, name) in [("X=a", "X"), ("x=A", "A"), ("-x=a", "-x"), (" x=a", " x")] {
            assert_eq!(
                refused(value),
                format!(
                    "HEPTASCOPE_SOURCE_ALIASES の名は 英小文字・数字・- だけで、英小文字か数字で始まる（{name}）"
                ),
                "{value}"
            );
        }
        // 今の名は HEPTASCOPE_SOURCES に在る物だけ。
        assert_eq!(
            refused("x=c"),
            "HEPTASCOPE_SOURCE_ALIASES の今の名 c は、HEPTASCOPE_SOURCES に無い"
        );
        // 前の名は、今あるデータソースの名を使えない。別名の先を、また別名の元にもしない。
        assert_eq!(
            refused("b=a"),
            "HEPTASCOPE_SOURCE_ALIASES の前の名 b は、今あるデータソースの名と重なる"
        );
        assert_eq!(
            refused("x=a,x=b"),
            "HEPTASCOPE_SOURCE_ALIASES の前の名 x が 2 度ある"
        );
    }

    #[test]
    fn 前の名に_決まった名の断りは無い_今あるデータソースの名だけを断る() {
        // 一覧に無い名なら、どの名も前の名に書ける。
        let settings = read(&[
            ("HEPTASCOPE_SOURCES", "usage=http://h:1"),
            ("HEPTASCOPE_SOURCE_ALIASES", "castlist=usage"),
        ])
        .unwrap();
        assert_eq!(
            settings.aliases,
            [("castlist".to_owned(), "usage".to_owned())]
        );
        // 一覧に在る名なら、同じ名でも断る。
        assert_eq!(
            read(&[
                ("HEPTASCOPE_SOURCES", "castlist=http://h:1,ci=http://h:2"),
                ("HEPTASCOPE_SOURCE_ALIASES", "castlist=ci"),
            ])
            .unwrap_err(),
            "HEPTASCOPE_SOURCE_ALIASES の前の名 castlist は、今あるデータソースの名と重なる"
        );
    }
}
