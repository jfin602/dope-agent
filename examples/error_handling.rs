fn divide(a: f64, b: f64) -> Result<f64, String> {
    if b == 0.0 {
        return Err("Cannot divide by zero".to_string());
    }

    Ok(a / b)
}

fn calculate() -> Result<f64, String> {
    let answer = divide(10.0, 0.0)?;

    Ok(answer * 2.0)
}

fn main() {
    match calculate() {
        Ok(value) => println!("Result: {value}"),
        Err(error) => println!("Error: {error}"),
    }
}
