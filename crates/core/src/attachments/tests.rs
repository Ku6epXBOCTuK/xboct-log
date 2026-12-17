use super::*;

#[test]
fn keeps_the_last_segment_of_a_path() {
    assert_eq!(safe_name("C:/logs/today log.txt"), "today log.txt");
    assert_eq!(safe_name("a/b/../../etc/passwd"), "passwd");
    assert_eq!(safe_name("   "), "file");
    assert_eq!(safe_name("отчёт.txt"), "_____.txt");
}
