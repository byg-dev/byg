; The single-threaded bootstrap lends joined Text until main or one test ends.
; Reserve one bounded region on first use, then append once per join. Every
; result has a trailing zero so slice can examine the byte at its end.
@runtime.storage = internal global i8* null
@runtime.used = internal global i64 0
declare i8* @malloc(i64)
declare void @free(i8*)
declare void @llvm.memcpy.p0i8.p0i8.i64(i8*, i8*, i64, i1 immarg)

define internal void @runtime.clear() {
  %storage = load i8*, i8** @runtime.storage
  call void @free(i8* %storage)
  store i8* null, i8** @runtime.storage
  store i64 0, i64* @runtime.used
  ret void
}

define hidden %byg.text @runtime.join(%byg.text* %items, i64 %count) {
entry:
  %current = load i8*, i8** @runtime.storage
  %empty = icmp eq i8* %current, null
  br i1 %empty, label %allocate, label %begin
allocate:
  %block = call i8* @malloc(i64 REGION_BYTES)
  %failed = icmp eq i8* %block, null
  store i8* %block, i8** @runtime.storage
  br i1 %failed, label %limit, label %begin
begin:
  %storage = load i8*, i8** @runtime.storage
  %start = load i64, i64* @runtime.used
  %full = icmp uge i64 %start, REGION_BYTES
  br i1 %full, label %limit, label %copy
copy:
  %i = phi i64 [0, %begin], [%next, %append]
  %offset = phi i64 [%start, %begin], [%end, %append]
  %slot = getelementptr %byg.text, %byg.text* %items, i64 %i
  %part = load %byg.text, %byg.text* %slot
  %size = extractvalue %byg.text %part, 1
  %room = sub i64 REGION_BYTES, %offset
  %fits = icmp ult i64 %size, %room
  br i1 %fits, label %append, label %limit
append:
  %from = extractvalue %byg.text %part, 0
  %to = getelementptr i8, i8* %storage, i64 %offset
  call void @llvm.memcpy.p0i8.p0i8.i64(i8* %to, i8* %from, i64 %size, i1 false)
  %end = add i64 %offset, %size
  %next = add i64 %i, 1
  %done = icmp eq i64 %next, %count
  br i1 %done, label %finish, label %copy
finish:
  %terminator = getelementptr i8, i8* %storage, i64 %end
  store i8 0, i8* %terminator
  %used = add i64 %end, 1
  store i64 %used, i64* @runtime.used
  %ptr = getelementptr i8, i8* %storage, i64 %start
  %len = sub i64 %end, %start
  %base = insertvalue %byg.text undef, i8* %ptr, 0
  %result = insertvalue %byg.text %base, i64 %len, 1
  ret %byg.text %result
limit:
  call void @exit(i32 46)
  unreachable
}
