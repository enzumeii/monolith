# Backoffice variant selection order

Source commit `e9b7c9d6f11485bcff307393de078f9111a701c4`. The real Backoffice web build was exercised in Chrome at 1440 × 960 with a controlled API fixture. The fixture supplied 101 existing variants over two pages, and the two candidates had Shopify IDs that sorted before the old IDs. The browser selected variant 9 before variant 2.

| Step | Screenshot |
| --- | --- |
| End of the original 101-row list | [Before](01-existing-bottom.png) |
| Variant 9 followed by variant 2 at the bottom | [Before saving](02-added-in-click-order.png) |
| New rows remain in order after saving | [Saved](03-saved-order.png) |
| Both pages reloaded, new rows and prices remain in order | [Reloaded](04-reloaded-order.png) |
| Variant 9 removed, saved, and re-added last | [Re-added](05-readded-at-bottom.png) |

[Browser assertions](browser-results.txt) check the complete list and save payload in addition to the visible rows. [PostgreSQL migration output](migration-results.txt) shows the legacy Shopify ID order preserved independently within each convention.

The image preview was also rechecked on both app builds. [Browser assertions](../image-preview-recheck/browser-results.txt)

[Real API regression](api-regression.txt) verifies the PUT response, both GET pages, price edits, and remove/save/re-add against PostgreSQL.
