-- The mark "Checked by SalmOS", see os_core::checks. An app can have it for several versions.
create table checks (
    -- The id of the app, as in `apps`. It doesn't have to be in Agora.
    app text not null,
    -- Which files were checked.
    fingerprint text not null,
    version text not null,
    at_ms integer not null,
    primary key (app, fingerprint)
) without rowid;
