### Fixed
- Photos > Look-alikes and Exact copies: a date typed for a copy stays its date also when it is the same as the moment its file was last saved. Before, such a date was taken for "only the saved date", so once Keep fills missing details it would have answered "This group changed" for that group every time (card 368).
- Photos > Look-alikes: what the page learns about a file's own date is remembered only when the file it read is the file Photos has listed; a file changed and then put back with its old size and time is read again (card 368).
- Photos > Look-alikes and Exact copies: a big RAW, TIFF or PNG picture whose details stand at its start is read only that far for its date (it was read up to 32 MB), and the reading no longer holds up the server's request threads (card 368).
