### Fixed
- Production checks (testing/avatar-input.py, photos_people_loose_input.py): PROD mode runs as the claude account (the avatar script no longer hard-codes "ada", which gave a 404 and a KeyError on production), skips the second-user steps, and never deletes a picture or people the account already has.
