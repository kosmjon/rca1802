$p = 'c:\Users\jonko\git\rca1802\sample-code\Forth-Jolly\forth.asm'
$c = [IO.File]::ReadAllText($p)
$c = $c.Replace('ldi     storage.1', 'ldi     high(storage)').Replace('ldi     storage.0', 'ldi     low(storage)')
$c = [regex]::Replace($c, '(?m)^\[GDJ\]\s*$', '; [GDJ]')
# a trailing comma at the end of a DB line (rcasm allows it)
$c = [regex]::Replace($c, '(?im)^(\s*(?:\w+:)?\s*db\s[^;\r\n]*?),(\s*(?:;.*)?)$', '$1$2')
[IO.File]::WriteAllText($p, $c)
