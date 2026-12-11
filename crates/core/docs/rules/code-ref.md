code_path is a repository-relative file path and code_symbol names a function,
class or method in that file. code_symbol requires code_path. Neither can be
absolute or leave the repository. The tracker stores no line number: the symbol
is the identity, and its position is found when the reference is used.
