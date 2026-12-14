# Convention selection capacity

Tested source commit: `592741e64d8fdb466b6acbf6d1dffcfa121ddc7f`.

| Test | Observed result |
| --- | --- |
| Local Backoffice in the in-app browser against an isolated HTTP fixture | Started with 250 saved variants. All 22 synthetic Multifandom Clickers could be selected, priced, and saved in a request with 22 changes. Reloaded, visited page 11, and saw all 22 Clickers in order and 272 selections total. The pagination nav has 12 px spacing and the buttons have 8 px by 14 px padding. |
| Local Customer Portal in the same browser against the isolated HTTP fixture | Opened Multifandom Clicker, added all 22 variants, then saw a 22-item quote for THB 605.00 in the cart. |
| Real local TCP API against Docker PostgreSQL and a controlled Shopify GraphQL server | PATCH starting at 250 returned 22 new rows. Three GET pages returned all 272 unique rows in saved order. A later edit and removal preserved the first page and a stale write returned 409. Customer catalogue opened with all 22 Clickers. Customer quote returned all 22 at THB 605.00. A later Shopify batch failure returned 502 and no partial catalogue. |
| Shopify array size in the isolated real API test | Catalogue read observed batches of 50, 50, 50, 50, 50, and 22. The quote read 22 IDs in one batch. |

The screenshot records show synthetic products, prices, and identifiers.

The live Shopify and local API verification independently saved 250 + 22 = 272 variants and browsed and quoted all 22 actual Multifandom Clickers for AUD 605.00. All membership changes were stored in the isolated local PostgreSQL database.

The final PR head 3dca22d318e6e89d95287a6ad0f06cdb8ebb281e keeps the observed behavior and adds an equivalent string update and explicit test assertion messages. Pinned Rust 1.99 backoffice Clippy passes.

Commit 5f4cda9f63e9aacde8cdf8675c9855a0caa4628b preserves the existing single Shopify read for up to 250 IDs. The unchanged 250-line catalogue and quote regression passed, as did the new 272-variant catalogue and 22-line quote regression.
