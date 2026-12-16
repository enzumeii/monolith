# Convention Orders verification

Product revision `548580c0df7a95cb4d4dfa4723c34a30df0613ff`. The real Backoffice and API ran locally with isolated PostgreSQL and a controlled Shopify server. All customers and payment references are synthetic.

| Scenario | Evidence |
| --- | --- |
| Order status from the convention list or editor and all seven fields | [Convention list](browser-convention-list.png), [desktop Orders tab](browser-desktop.png) |
| Exact payment amount and currency, QR draft conversion, and subsequent page | [After conversion](browser-converted.png), [page two](browser-page-two.png) |
| Loading recovery, empty convention, and narrow viewport | [Retry](browser-retry.png), [empty convention](browser-empty.png), [mobile contact columns](browser-mobile.png), [mobile status columns](browser-mobile-status.png) |
| Browser and API results | [Browser assertions](browser-assertions.txt), [sanitized HTTP responses](browser-http.txt), [build and revision](browser-build.txt) |
