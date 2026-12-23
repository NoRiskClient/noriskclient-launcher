CREATE TABLE chat_history (
    account      TEXT    NOT NULL,
    experimental INTEGER NOT NULL,
    chat_id      TEXT    NOT NULL,
    messages     TEXT    NOT NULL,
    complete     INTEGER NOT NULL,
    synced_at    INTEGER NOT NULL,
    PRIMARY KEY (account, experimental, chat_id)
);
