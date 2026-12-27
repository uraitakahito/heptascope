// 本の「サーバーの API」のページ（index.html）の Redoc を起こす。
// 描く OpenAPI は、#redoc-container の data-spec-url（同じ site の heptascope.openapi.json）。
// その頭の説明（info.description。code から作った、どの口にも当たる誤り）の後に、data-guide-url の Markdown（手で書いた決まり。guide.md）を足す。Redoc は、その中の見出し（# と ##）を
// 左の欄に並べる（anchor は #section/<見出し> と #section/<見出し>/<下の見出し>。口は #operation/<operationId>）。
// 字は端末の字（外から字を取らない。ページの Content-Security-Policy が止める）。
(function () {
  "use strict";
  var container = document.getElementById("redoc-container");
  var sans = 'system-ui, -apple-system, "Hiragino Sans", "Noto Sans JP", sans-serif';
  var mono = 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';

  function load(url, read) {
    return fetch(url).then(function (response) {
      if (!response.ok) throw new Error(url + ": " + response.status);
      return read(response);
    });
  }

  // 本の検索が当てた見出し（#上限 などの、mdBook の見出しの id）で開いた時は、同じ名の Redoc の節へ移る。
  function follow() {
    var hash = decodeURIComponent(location.hash.slice(1));
    if (!hash || hash.indexOf("/") !== -1) return;
    var found = document.querySelector('[id^="section/"][id$="/' + CSS.escape(hash) + '"], [id="section/' + CSS.escape(hash) + '"]');
    if (found) location.replace("#" + found.id);
  }

  Promise.all([
    load(container.getAttribute("data-spec-url"), function (r) { return r.json(); }),
    load(container.getAttribute("data-guide-url"), function (r) { return r.text(); }),
  ])
    .then(function (loaded) {
      var spec = loaded[0];
      spec.info.description = (spec.info.description || "") + "\n" + loaded[1];
      Redoc.init(
        spec,
        {
          // 上の帯（sticky）の下に見出しが隠れないよう、帯の高さだけずらす。
          scrollYOffset: ".api-reference-bar",
          // OpenAPI に servers は無い（server は、動かす環境の 127.0.0.1 で動く）。
          hideHostname: true,
          // 左の欄の口は、パスで並べる（説明の 1 行目は長く、`…` の字もそのまま出る）。
          sideNavStyle: "path-only",
          expandResponses: "200",
          jsonSampleExpandLevel: 3,
          theme: {
            typography: {
              fontFamily: sans,
              headings: { fontFamily: sans },
              code: { fontFamily: mono },
            },
          },
        },
        container,
        function (error) {
          if (error) {
            console.error("Redoc が OpenAPI を描けなかった", error);
            return;
          }
          follow();
        },
      );
    })
    .catch(function (error) {
      console.error("「サーバーの API」のページを読めなかった", error);
    });
})();
