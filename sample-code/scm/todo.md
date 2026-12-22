* redirect calls to multdiv to scmexpr then remove it
* read entire command into a buffer and then dispatch to cmd handler
* update cmd handler parsing to use scmexpr for addresses and counts
* start:end vs start#len 
* use sentinel or CR to tell if end of line buffer?