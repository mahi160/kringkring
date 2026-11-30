-- Menu items an employee chose to hide from their own menu.
CREATE TABLE hidden_menu_items (
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    item_id INTEGER NOT NULL REFERENCES menu_items (id),
    PRIMARY KEY (user_id, item_id)
);
