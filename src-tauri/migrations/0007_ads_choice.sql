CREATE TABLE ads_choice (
    id             INTEGER PRIMARY KEY CHECK (id = 1),
    choice         TEXT    NOT NULL CHECK (choice IN ('on', 'off')),
    decided_at     INTEGER NOT NULL,
    declines       INTEGER NOT NULL DEFAULT 0,
    next_ask_at    INTEGER,
    reminder_views INTEGER NOT NULL DEFAULT 0,
    last_view_at   INTEGER
);
