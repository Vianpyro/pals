INSERT INTO accounts (id) VALUES ('00000000-0000-0000-0000-000000000001');
INSERT INTO spaces (id, course, term, title, owner) VALUES
    ('log200', 'log200', 'a26', 'Structures de données et algorithmes', '00000000-0000-0000-0000-000000000001'),
    ('log121', 'log121', 'a26', 'Conception orientée objet', '00000000-0000-0000-0000-000000000001'),
    ('log201', 'log201', 'a26', 'Programmation avancée', '00000000-0000-0000-0000-000000000001');
INSERT INTO roles (space, name, rank) SELECT id, role, rank FROM spaces, (VALUES ('student', 1), ('ta', 2)) AS preset(role, rank);
INSERT INTO role_capabilities (space, role, capability)
SELECT id, role, capability::capability FROM spaces, (VALUES ('student', 'run'), ('ta', 'run'), ('ta', 'view_results')) AS granted(role, capability);
