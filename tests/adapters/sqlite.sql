-- sample.store#Item
CREATE TABLE catalog_items (
    display_name TEXT NOT NULL,
    in_stock TEXT,
    is_listed TEXT NOT NULL,
    warehouse_id INTEGER NOT NULL,
    item_key TEXT NOT NULL,

    PRIMARY KEY (warehouse_id, item_key)
);
