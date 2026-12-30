// The tag of the exception that a jump throws. Clang 19 defines it in each object file that uses
// jumps, and Clang 22 in none. The build compiles this file without the option for jumps, so that
// Clang does not define the tag here too.
__asm__ (".weak __c_longjmp\n.tagtype __c_longjmp i32\n__c_longjmp:\n");
