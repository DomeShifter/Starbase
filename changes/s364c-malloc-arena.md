### Smaller memory use on big libraries
- The server container now sets MALLOC_ARENA_MAX=2, which keeps memory flat on large photo libraries (742 MB instead of 1.34 GB at 100,000 pictures). A value you set yourself still wins.

Data checklist: no data change
