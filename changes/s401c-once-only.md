### Fixed

- Card 401: Sheets, in a file several people have open: when the connection drops just as you change something, the change is done once, not twice, also when Starbase restarts at that moment. If Starbase can't tell whether something you typed arrived, it lists the cells with what you typed. And when a spreadsheet can't be saved, the title row says "Not saved" with the reason until it is, also after you open or reload it.

Can now: keep working in a shared spreadsheet through a dropped connection without a row put in twice or your old value written over a newer one, and see that a spreadsheet isn't saved after opening it again.
Area: sheets
