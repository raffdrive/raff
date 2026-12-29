-- The search knows on which page the words of a PDF are now. They are read once more, in the
-- background, and found all the time.
update contents set looked = null where looked = 'done' and file_kind = 'pdf';
