### Changed

- Docs: the English spelling dictionaries are no longer built into the app. Docs downloads the
  shared dictionary files (the ones Sheets and Slides already use) the first time spelling is on,
  and the browser keeps them for later visits, so the Docs download is smaller. While a dictionary
  is still loading no word is underlined. Docs now checks English with the same word lists and
  rules as Sheets and Slides.
- The dictionary files are fetched from a versioned address (`/spell/<hash>/<lang>/...`) the server lets the browser keep for good, so a new dictionary is downloaded once and then comes from the cache. The plain address still works.
