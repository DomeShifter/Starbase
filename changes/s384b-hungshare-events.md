### Changed
- Tests: the hung-share Bin tests (clean-up job and Bin page) no longer depend on a give-up timer: the test tells the job when to give up, so a busy build machine cannot make them fail; the file-list lock test checks its lock numbers by adding them up instead of against a time bar (card 384).
