ALTER TABLE requests ADD COLUMN note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 300);

CREATE TABLE personal_presets (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 80),
    hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    UNIQUE (user_id, name)
);

CREATE TABLE request_lines (
    id INTEGER PRIMARY KEY,
    request_id INTEGER NOT NULL REFERENCES requests (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position BETWEEN 1 AND 7),
    item_id INTEGER REFERENCES menu_items (id),
    custom_text TEXT,
    UNIQUE (request_id, position),
    CHECK ((item_id IS NOT NULL AND custom_text IS NULL) OR
           (item_id IS NULL AND custom_text IS NOT NULL AND length(trim(custom_text)) BETWEEN 1 AND 80))
);

CREATE TABLE request_line_modifiers (
    line_id INTEGER NOT NULL REFERENCES request_lines (id) ON DELETE CASCADE,
    modifier_id INTEGER NOT NULL REFERENCES modifiers (id),
    PRIMARY KEY (line_id, modifier_id)
);
