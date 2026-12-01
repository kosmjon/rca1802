{complete copy}
program copyprog;
const
    ENDFILE = -1;
    NEWLINE = 10;
type
    character = -1..127;

{getc}
function getc (var c: character) : character;
var
    ch : char;
begin
    if (eof) then
        c := ENDFILE
    else if (eoln) then begin
        readln;
        c := NEWLINE
    end
    else begin
        read(ch);
        c := ord(ch)
    end;
    getc := c
end;

{putc}
procedure putc (c : character);
begin
    if (c = NEWLINE) then
        writeln
    else
        write(chr(c))
end;

{copy}
procedure mycopy;
var
    c : character;
begin
    while (getc(c) <> ENDFILE) do
        putc(c)
end;

begin {main}
    mycopy
end.
