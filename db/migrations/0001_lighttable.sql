-- How long things stay; one row, changed by admins.
create table settings (
    is_only boolean primary key default true check (is_only),
    private_hours integer not null default 24,
    shared_days integer not null default 90,
    version_days integer not null default 30
);
insert into settings default values;

create table artifacts (
    id text primary key,
    title text not null,
    created_at timestamptz not null default now(),
    -- the title, the files or the recipients
    changed_at timestamptz not null default now(),
    expires_at timestamptz not null,
    -- the term somebody chose; the longest one when null
    keep_hours integer,
    creator_kind text not null check (creator_kind in ('person', 'crew')),
    creator_id text not null,
    creator_name text not null,
    -- the person in whose list it is "mine"; this gives no right
    owner_id text,
    current_number integer,
    last_number integer not null default 0,
    -- a creator that repeats a request with the same key gets the same artifact
    request_key text,
    unique (creator_id, request_key)
);
create index on artifacts (expires_at);
create index on artifacts (owner_id);
create index on artifacts (changed_at desc, id desc);

create table versions (
    id text primary key,
    artifact_id text not null references artifacts on delete cascade,
    -- null while files are still uploaded
    number integer,
    -- the version it was made from; it can become the current one only while that still is
    based_on integer,
    -- whether it began with the files of that version
    keeps_files boolean not null default false,
    author_kind text not null check (author_kind in ('person', 'crew')),
    author_id text not null,
    author_name text not null,
    created_at timestamptz not null default now(),
    -- when an old version is deleted; null for the current one
    ends_at timestamptz,
    files integer not null default 0,
    bytes bigint not null default 0,
    start_path text,
    unique (artifact_id, number)
);
create index on versions (ends_at) where ends_at is not null;
create index on versions (created_at) where number is null;

-- What lies in the store. A row is there before the object and stays until the object is gone; so it survives its
-- artifact and refers to it without a constraint.
create table blobs (
    id text primary key,
    artifact_id text not null,
    state text not null check (state in ('uploading', 'stored', 'deleting')),
    size bigint not null default 0,
    sha256 text not null default '',
    created_at timestamptz not null default now()
);
create index on blobs (artifact_id);
create index on blobs (created_at) where state <> 'stored';

create table files (
    version_id text not null references versions on delete cascade,
    path text not null,
    blob_id text not null references blobs,
    primary key (version_id, path)
);
create index on files (blob_id);

-- The names of people, groups and crews, as they were known last.
create table principals (
    kind text not null check (kind in ('person', 'group', 'crew')),
    id text not null,
    name text not null,
    mail text,
    -- when the directory was asked last
    checked_at timestamptz not null default now(),
    -- since when the directory no longer has them
    gone_since timestamptz,
    primary key (kind, id)
);

create table grants (
    artifact_id text not null references artifacts on delete cascade,
    kind text not null check (kind in ('person', 'group', 'organisation', 'crew')),
    -- empty for the organisation
    recipient_id text not null,
    access text not null check (access in ('read', 'edit')),
    primary key (artifact_id, kind, recipient_id),
    check (kind <> 'organisation' or (recipient_id = '' and access = 'read'))
);
create index on grants (kind, recipient_id);

-- What crews were given in messages. It works as long as the giver has the right.
create table passes (
    artifact_id text not null references artifacts on delete cascade,
    crew_id text not null,
    from_kind text not null check (from_kind in ('person', 'crew')),
    from_id text not null,
    access text not null check (access in ('read', 'edit')),
    primary key (artifact_id, crew_id, from_kind, from_id)
);
create index on passes (crew_id);

create table links (
    -- of the token; whoever reads the database cannot use the link
    hash text primary key,
    artifact_id text not null references artifacts on delete cascade,
    version_id text not null references versions on delete cascade,
    direction text not null check (direction in ('read', 'upload')),
    -- the right its issuer has to have when it is used: old versions are for editors
    needed text not null check (needed in ('read', 'edit')),
    issuer_kind text not null check (issuer_kind in ('person', 'crew')),
    issuer_id text not null,
    issuer_name text not null,
    expires_at timestamptz not null
);
create index on links (expires_at);

-- So that an old address says what happened.
create table tombstones (
    artifact_id text primary key,
    ended_at timestamptz not null,
    is_expired boolean not null
);

create table mcp_sign_ins (
    id text primary key,
    client_hash text not null,
    person_id text not null,
    person_name text not null,
    entra_refresh_token bytea not null,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null
);

create table mcp_tokens (
    hash text primary key,
    sign_in_id text not null references mcp_sign_ins on delete cascade,
    kind text not null check (kind in ('code', 'access', 'refresh')),
    redirect_uri text,
    code_challenge text,
    used_at timestamptz,
    expires_at timestamptz not null
);
create index on mcp_tokens (sign_in_id);
