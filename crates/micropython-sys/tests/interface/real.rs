use crate::common::*;
#[test]
fn real() {
    let mut host = Host::default();
    let mut memory = vec![std::mem::MaybeUninit::uninit(); 64 * 1024 * 1024];
    assert_eq!(start(&mut memory), micropython_sys::OK);
    run(&mut host, 128 * 1024, || {
        println!("{:?}", execute("def fill(first, last):\n for i in range(first, last): hasattr(i, 'x' * (i % 40) + str(i))").is_ok());
        println!(
            "fill {:?}",
            execute("try:\n fill(0, 66000)\nexcept RuntimeError as e: print(e)").is_ok()
        );
        println!(
            "def {:?}",
            execute("def brand_new_function(): pass\nprint(brand_new_function)").is_ok()
        );
    });
    println!("OUTPUT {}", host.output);
}
