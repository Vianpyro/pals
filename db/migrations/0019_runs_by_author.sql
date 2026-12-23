-- Every page a student opens reads their runs, and the queue keeps all runs of the term
CREATE INDEX jobs_author_idx ON jobs (author, space, activity, exercise);
