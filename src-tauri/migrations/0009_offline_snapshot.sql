CREATE TABLE offline_snapshot (
    account      TEXT    NOT NULL,
    experimental INTEGER NOT NULL,
    part         TEXT    NOT NULL,
    data         TEXT    NOT NULL,
    PRIMARY KEY (account, experimental, part)
);
