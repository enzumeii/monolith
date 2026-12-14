# Product image preview browser evidence

Source commit `9176eddca3d3752b72ecb92f3049e9e06a29e15b`.

The real local Backoffice and Customer Portal web builds were exercised in Chrome using a fixture API and synthetic images. Desktop viewport was 1440 × 960. The customer touch viewport was 390 × 844.

| Scenario | Expanded | After clicking or tapping outside |
| --- | --- | --- |
| Backoffice catalogue product | [Screenshot](backoffice-catalogue-product-open.png) | [Screenshot](backoffice-catalogue-product-closed.png) |
| Backoffice catalogue variant | [Screenshot](backoffice-catalogue-variant-open.png) | [Screenshot](backoffice-catalogue-variant-closed.png) |
| Customer catalogue product | [Screenshot](customer-catalogue-product-open.png) | [Screenshot](customer-catalogue-product-closed.png) |
| Customer product detail variant | [Screenshot](customer-detail-variant-open.png) | [Screenshot](customer-detail-variant-closed.png) |
| Customer variant on touch viewport | [Screenshot](customer-mobile-variant-open.png) | [Screenshot](customer-mobile-variant-closed.png) |

[Browser assertions](browser-results.txt) include the Backoffice selected-variant row, the customer product detail and cart, the nested catalogue picker, image sizing, dismissal via Escape, and focus restoration. Assertions confirmed the expanded view has no close button and stays open when clicking inside.
