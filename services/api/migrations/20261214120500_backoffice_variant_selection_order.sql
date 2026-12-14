ALTER TABLE convention_variants
    ADD COLUMN selection_position INTEGER CHECK (selection_position > 0);

WITH ranked_variants AS (
    SELECT id,
           ROW_NUMBER() OVER (
               PARTITION BY convention_id
               ORDER BY shopify_variant_id COLLATE "C"
           ) AS selection_position
    FROM convention_variants
)
UPDATE convention_variants AS variant
SET selection_position = ranked.selection_position
FROM ranked_variants AS ranked
WHERE variant.id = ranked.id;
