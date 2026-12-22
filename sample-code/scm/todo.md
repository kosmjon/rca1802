* redirect calls to multdiv to scmexpr then remove it
X read entire command into a buffer and then dispatch to cmd handler
* update cmd handler parsing to use scmexpr for addresses and counts
X start:end vs start#len 
X use sentinel or CR to tell if end of line buffer?