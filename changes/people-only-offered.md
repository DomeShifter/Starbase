### Fixed
- Photos › People: after you name somebody, merge, answer Yes or No, hide a face, give a face to somebody or press Undo, faces that were already found in your photos are never added to a person without you seeing them. They come up as a question ("Is this Sam?"), however much they look alike. Before, one answer could pull in faces nobody had looked at (card 653).
- The same goes for faces found later in an old photo, and for the faces of a photo you edit, also when nobody was found in it before you turned or cropped it.
- After this update the faces already in your library are only offered too, whatever was answered before.
- Turn a photo and turn it back: the people in it keep their names. Before, a named face was gone from the photo until it was turned again.
- A photo turned before this update shows what it showed before when it is turned back; nothing is taken away.
- When a photo is looked at again and no face is found, the names given in it stay.
- Two people in one photo who look alike keep their own names when it is turned or cropped. Before, the one without a name could take the other's.
- Faces in new photos that clearly match somebody still join by themselves, as before.
- A guess whose "Yes, this is Sam" you had taken back no longer gets that Yes again when somebody undoes a later change to the face.

Can now: name and correct people without wrong faces joining unseen
Area: Photos

Data checklist:
- Identity: a face is known by its number; a number given again to a new photo's face counts as new after the next answer.
- Ownership and access: who may answer about which faces did not change.
- Undo scope: Undo puts back what it did before; it only stops others from joining because of it.
- Trusting the page: nothing new is taken from the page.
- Paths: no files are read or written.
- Time: by face number, never by the clock.
- Unavailable or empty: an index without faces keeps no note; a failed write takes the answer back with it.
- At the same time: the note is written in the same step as the answer; a grouping worked out before the answer and written after it adds nobody.
- Partly failed: answer and note are saved together or not at all.
- Through the route: naming, merging and Undo are tested through the server's own routes.
- Privacy: face data somebody deleted doesn't return when a photo is turned back; nothing new leaves the server or goes into a log.
- Old data: four small tables of its own, made when first used; no new index version, so the version before opens it. The first start puts down once which photos were looked at and that the faces there are only offered; it deletes nothing.
