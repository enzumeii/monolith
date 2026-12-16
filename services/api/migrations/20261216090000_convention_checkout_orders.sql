ALTER TABLE checkouts
    ADD COLUMN customer_email TEXT;

CREATE INDEX checkouts_by_convention_created
    ON checkouts (convention_id, created_at DESC, id DESC);
