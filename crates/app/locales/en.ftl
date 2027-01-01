# heptascope の画面の字（英語）。鍵と変数の名は ja.ftl と同じ（crates/app/tests/locales.rs が見る）。
# 左の盤は幅 236 px・上の帯は高さ 40 px に決めてあるので、字は短く選ぶ（盤の幅は変えない）。
# 数え上げ（$rows・$points・$count）は数で渡るので、複数形は Fluent の選び（[one]・*[other]）で書く。

## 上の帯

top-period = Period
top-reload = Reload all
top-read-at = Read all { $time } · { $rows ->
        [one] 1 row
       *[other] { $rows } rows
    } · { $points ->
        [one] 1 pt
       *[other] { $points } pts
    }
top-extended-at = Topped up { $time } (last 3 h) · { $rows ->
        [one] 1 row
       *[other] { $rows } rows
    } · { $points ->
        [one] 1 pt
       *[other] { $points } pts
    }
top-counts = { $rows ->
        [one] 1 row
       *[other] { $rows } rows
    } · { $points ->
        [one] 1 pt
       *[other] { $points } pts
    }
top-loading = Loading all
top-extending = Topping up
# 上の帯の言語の選び箱の、読み上げの名（画面には出ない。箱には今の言語の名が出る）。
top-language = Language
# 上の帯の、読めた時刻と数の後ろの区切り（自動の読み直しの間の字の前に置く）。
top-dot = ·
# 上の帯の、自動の読み直しの間（$every は refresh-5 などの字）。
top-refresh-every = every { $every }
top-refresh-off = auto reload off
screen-scatter = Scatter
screen-space = Space
period-hour = 1h
period-day = 1d
period-week = 7d
period-month = 31d
period-quarter = 90d
period-year = 1y

## 知らせの帯と、読めない時の画面

notice-failure = { $title } ({ $text }). Showing rows read at { $time }.
# データソースを言う字（まだ決めていない時と、入口の名を帯と選ぶ画面で言う時）。
source-none = the data source
source-from-url = { $name } from #source
source-from-memory = { $name } (chosen before)
notice-source-unlisted = Cannot read the data source list, so reading { $source } without checking it against the list. Reload to read the list again.
notice-source-dropped = { $source } is not in the data source list, so showing { $now }.
notice-source-dropped-choose = { $source } is not in the data source list. Choose another data source.
choose-title = Choose a data source
choose-text = This browser remembers the data source you choose and opens it next time.
sources-unread-title = Cannot read the data source list
sources-unread-text = No data source can be chosen, so nothing has been read.
sources-loading = Reading the data source list…
notice-cut-pages = Partial: stopped at the page limit. Shorten the period to read all rows.
notice-cut-time = Partial: stopped at the { $source } time limit. Shorten the period or reload later.
notice-cut-size = Partial: stopped at the size limit. Shorten the period to read all rows.
notice-cut-joined = Partial: the answer for table { $table } is partial (keys without a partner and unmatched counts may grow).
# heptascope の server が上限で止めた答え（header Heptascope-Cut）で、読む量が「止める」の時、$text（notice-cut-pages などの字）に添える。
notice-cut-hint = { $text } Set "Don't stop" in Settings to read all rows.
# header の無い途中まで（データソースが切った・古い server・知らない訳）。誰が切ったかを決めつけない。
notice-cut-source = Partial: the answer from { $source } is partial. Shortening the period may read all rows.
# 読む量が「止めない」で、続きを読んでいる間（$turns は何回目の続きの問いか、$rows は継いだ行の数）。
notice-following = Reading on: request { $turns } · { $rows ->
        [one] 1 row
       *[other] { $rows } rows
    } (rows read so far are shown)
notice-follow-stop = Stop here
notice-follow-stopped = Partial: stopped reading ({ $rows ->
        [one] 1 row
       *[other] { $rows } rows
    }).
notice-follow-looped = Partial: stopped because the data source returned a continuation mark it had returned before.
notice-follow-failed = Partial: could not read the rest ({ $rows ->
        [one] 1 row
       *[other] { $rows } rows
    }).
notice-joined-failure = { $title }: { $text }
notice-points-missing = No table describes the #points join "{ $join }", so the data source's own rows are shown.
# 散布図で描く点（図の枠の内で、絞りに合う点）が上限を越えたので、点を描かなかった（$points は描く点の数）。
notice-scatter-over = The scatter plot draws up to 1.5 million points (now { $points }). Filter, zoom in, or view them in Space to draw them.
joined-failure-title = Cannot draw the join "{ $join }"
joined-failure-read = Cannot read table { $table } ({ $why })
joined-failure-entity = Table { $table } has no { $on } key column
joined-failure-within = Table { $table } has no period column { $field }, or it is not a time column
joined-failure-table = The answer for table { $table } does not match the join's table
joined-failure-count = The number of tables read does not match the join
joined-failure-gone = None of the tables read describes this join any more
joined-failure-unsearched = Could not read { $sources }, so the search for the join is incomplete
failure-source-title = Cannot reach { $source }
failure-source-unreadable-title = Cannot read the { $source } answer
failure-source-refused-title = { $source } refused this request ({ $status })
failure-connect-title = Cannot connect to the server
failure-busy-title = Cannot read now
failure-unreadable-title = Cannot read
failure-connect = Cannot connect to the heptascope server
failure-source = The server cannot ask { $source }
failure-source-unreadable = The server rejected the { $source } answer (shape, type, size, or mismatch)
failure-source-refused = Some data sources refuse long periods. Read again with a shorter period
failure-busy = The server is busy or took too long
failure-status = The server answered { $status }
failure-unreadable = Cannot read the server's answer
retry = Retry
center-loading = Loading { $source } rows…
center-empty-source = No { $source } rows in this period.
center-seeking = Looking for the join "{ $join }"…
center-loading-joined = Reading the tables of the join "{ $join }"…
center-empty-joined = No points of the join "{ $join }" in this period.

## 左の盤

side-source = Data source
# 切り替えの button: ほかのデータソースと題が重なった時の字。
side-source-named = { $title } ({ $name })
side-kind = Points
side-kind-source = Data source rows
side-unit-keys-bucket = 1 point = { $bucket } (UTC) per { $keys }
side-unit-keys = 1 point = per { $keys }
side-unit-bucket = 1 point = { $bucket } (UTC)
side-unit-row = 1 point = 1 row
side-unit-join = {", "}
side-unit-hidden-key = hidden key
side-unmatched = Not joined
side-unmatched-line = { $table }: rows without a key { $keyless } · keys without a partner { $partnerless } ({ $by })
side-unmatched-sum = sum of { $field }
side-unmatched-rows = row count
joined-table = { $title } · { $table }
joined-column = { $label } ({ $table })
side-fields = Fields
side-fields-hint = Pick fields for axes, color, size, shape
side-no-plot = No plot visible
side-no-plot-hint = Open a Scatter or Space tab to pick fields
slot-x = X axis
slot-y = Y axis
slot-z = Z axis
slot-color = Color
slot-size = Size
slot-shape = Shape
slot-shape-none = (none)
slot-shape-space = Shape works in Space (3D) only
term-info = About { $slot }
term-open = Read in the glossary ↗
term-open-for = Read { $dim } in the glossary
term-none = No glossary entry
link-open = Open ↗
link-named = { $name } ↗
link-open-for = Open { $name } for { $dim }
link-open-unnamed-for = Open the link ({ $host }) for { $dim }
slot-spacing-hover = { $slot } scale: { $spacing }
spacing-log = log
spacing-linear = linear
align-title = Same scale
align-hover = Align the { $axis } axis
align-why-not-number = Not a numeric field
align-why-no-unit = Field without a unit
align-why-spacing = Different scale
align-why-unit = Different unit
align-stretched = { " · " }{ $axis } stretched
align-squashed = { " · " }{ $axis } squashed to { $ratio }
align-squashed-note = Gaps along a squashed axis look small. Uncheck that axis to see them.
align-free = All axes stretched (not aligned)
align-squash-free = Aligning would squash { $axis } to { $ratio }, so stretched
align-none = Nothing to align (needs 2 same-unit axes)
legend-color = Color: { $dim }
legend-size = Size: { $dim }
legend-shape = Shape: { $dim }
legend-shape-missing = No value
legend-more = { $count } more
legend-range = { $low } – { $high }
legend-size-max = Largest in the point (not a sum)
legend-size-min = Smallest in the point (not a sum)
legend-size-far = Farther points are drawn smaller

## 名の無い印

name-none = (none)
# Added when a long value is cut in the right panel ({ $n } is the original length).
shown-whole = { " " }(of { $n } characters)

## 散布図

pane-scatter = Scatter (2D)
pane-space = Space (3D)
pane-table = Table
axis-side-x = X
axis-side-y = Y
axis-name = { $side }: { $dim }
axis-name-cell = { $side }: { $dim }  1 cell = { $unit }
axis-name-spread = { $side }: { $dim } (jittered)
unit-month = 1 mo
unit-week = 1 wk
unit-day = 1 d
unit-six-hours = 6 h
unit-hour = 1 h
unit-ten-minutes = 10 min
unit-tenfold = ×10
point-hover-line = { $name }: { $value }

## 空間

space-axis = { $axis }: { $dim }
space-axis-cell = { $axis }: { $dim } ({ $unit }/cell)
space-axis-spread = { $axis }: { $dim } (jittered)
space-hint = Drag: rotate · Wheel: zoom · Double-click: reset · Click: select
space-canvas = Space plot
space-unable = This browser cannot draw 3D (it lacks WebGL2 EXT_color_buffer_float). The scatter plot and the table still work.
gpu-lost = The GPU stopped, so the screen cannot be drawn. Please reload the page (your settings are kept in the URL).
style-title = Rendering
style-auto = Auto
style-auto-hover = Draw in fine quality, and switch to light if drawing is slow
style-full = Fine
style-full-hover = Draw soft shadows, shading and glow (never switches, even if slow)
style-lite = Light
style-lite-hover = Draw shadows and highlights only
style-lowered = Drawing is slow, so the light rendering is used

# Drawing speed panel (F, the Rendering checkbox, URL fps=1).
gauge-title = Drawing speed
gauge-close = F to close
gauge-idle = idle
gauge-fps = { $fps } fps
gauge-none = —
gauge-frame = Frame median { $median } ms · slow { $slow }%
gauge-lines = Grey: 60 Hz frame · Yellow: lighten at { $slow } ms
gauge-gpu = GPU (points) { $ms } ms
gauge-gpu-webgl = GPU: not measurable (WebGL2)
gauge-gpu-unable = GPU: not measurable
gauge-gpu-wait = GPU (points) —
gauge-cpu-wait = CPU —
gauge-times = { $gpu } · { $cpu }
gauge-cpu = CPU { $ms } ms
gauge-look = Rendering { $look }
gauge-auto = { $look } (auto)
gauge-coarse = Light (half detail)
gauge-size = { $width }×{ $height } px · { $points } points
gauge-short = { $fps } · { $gpu } · { $look }
gauge-check = Show drawing speed (F)
gauge-check-hover = Show at the top right of the space plot: fps (frames drawn in the last second; capped by the display refresh, 60 on a 60 Hz display), frame time, GPU and CPU time, and the current rendering. Nothing is counted while idle
space-arrow = { $axis } { $dim }
space-chosen = Selected point
space-chosen-hint = Click a point to show it here
space-raw = Raw rows
space-raw-none = No rows
space-raw-more = { $rows ->
    [one] 1 more row
   *[other] { $rows } more rows
}
note-open = Read more ↗
note-open-for = { $dim } { $value }: Read more ↗
note-none = No note
note-page = All notes ↗
note-page-for = { $dim }: All notes ↗

## 表と、しまった帯

table-filter = Filter
table-filter-hint = Filter by name
table-shut = ▼ Hide
table-open = ▲ Show table
table-count = { $count ->
        [one] 1 pt
       *[other] { $count } pts
    }
table-sort = Sort: { $dim }

## 時の帯

strip-play = ▶ Play
strip-stop = ■ Stop
strip-canvas = Time strip
strip-bars = Bars: { $dim } · { $width } each
strip-bars-points = Bars: points · { $width } each
strip-days = { $count ->
        [one] 1 day
       *[other] { $count } days
    }
strip-hours = { $count ->
        [one] 1 hour
       *[other] { $count } hours
    }
strip-minutes = { $count ->
        [one] 1 minute
       *[other] { $count } minutes
    }
strip-seconds = { $count ->
        [one] 1 second
       *[other] { $count } seconds
    }
strip-millis = { $count ->
        [one] 1 millisecond
       *[other] { $count } milliseconds
    }

## 設定の画面（上の帯の右の端の歯車で開く）

# 歯車の読み上げの名（止めている時は、止めていることも言う）。
settings-gear = Settings
settings-gear-stopped = Settings (auto reload off)
settings-back = ← Back (Esc)
settings-refresh = Auto reload
settings-about = About this screen
settings-refresh-every = Reload every
settings-refresh-note = While the screen is drawn, it reloads once the chosen interval has passed since the last load started (not in a hidden tab). When off, it does not reload on its own; it loads when you press Reload or change the period or data source.
settings-browser = Settings are kept in this browser only (another browser opens with the defaults).
settings-read = Read amount
settings-read-limit = At the limit
settings-read-note = "Stop" stops at heptascope's limits for one read (rows, pages, size, time) and shows the rows read so far. "Don't stop" asks for the rest of a stopped answer one request at a time with its continuation mark, and reads all rows (press "Stop here" in the band to stop; large amounts take time and use more browser memory). Answers the data source cut short itself are not continued either way.
settings-read-browser = The read amount is kept in this browser only and not in the URL (other browsers and other people open with "Stop").
settings-version = heptascope { $version }
settings-licenses = Licenses of the software in this screen
# 自動の読み直しの間の名（設定の画面の選び。帯の「every { $every }」にも入る）。
refresh-off = Off
refresh-5 = 5 min
refresh-10 = 10 min
refresh-30 = 30 min
refresh-60 = 1 hour
read-limit-stop = Stop (at the limits)
read-limit-all = Don't stop (read all)
