UPDATE menu_items SET active = 0 WHERE id IN (2, 4);
UPDATE menu_items SET name_en = 'Coffee', name_bn = 'কফি' WHERE id = 3;
INSERT INTO menu_items (id, name_en, name_bn, sort_order, color, icon)
VALUES (5, 'Biscuits', 'বিস্কুট', 40, 'brick', 'snack');
