-- The whole database of the server. It runs at each start, so it must change nothing that is there.

create table if not exists apps (
    -- In small letters, because GitHub makes no difference.
    repo text primary key,
    -- A Listing as JSON, without `used`.
    listing text not null,
    -- What a search looks at, in small letters.
    words text not null,
    kind text not null,
    -- When the repository last had something new.
    at_ms integer not null,
    used integer not null default 0,
    -- Set by hand to take an app out for good: update apps set blocked = 1 where repo = '…';
    blocked integer not null default 0
);

-- Who has which app. `who` is another one for each app, so nobody can see what else a person has.
create table if not exists uses (
    repo text not null,
    who text not null,
    primary key (repo, who)
) without rowid;

create table if not exists cards (
    handle text primary key,
    key text not null unique,
    at_ms integer not null,
    -- A Signed with a Card, as JSON.
    signed text not null
);

create table if not exists letters (
    receiver text not null,
    id text not null,
    at_ms integer not null,
    -- A Signed with an Envelope, as JSON.
    signed text not null,
    primary key (receiver, id)
);
create index if not exists letters_by_age on letters (at_ms);
