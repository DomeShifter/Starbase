#!/usr/bin/env python3
"""Real-input check for review #11/#12 (unrun: verify helper runs it).
1. Photos: type 'gpszzzzq' in search; expect no results.
2. Click Places on the left: the search box must be empty, and Places must show the GPS pictures
   (seed with: testing/seed.py --set gps). Snapshot 'query' must be ''.
3. Type 'gpszzzzq' while on Places: line reads 'No pictures with a position match the search or filter.'
Use house targets 'drive:search' and 'Places'; wait_until='commit' (Firefox load hang note)."""
