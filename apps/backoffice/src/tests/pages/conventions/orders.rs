use super::*;

#[test]
fn orders_route_round_trips_the_opaque_cursor() {
    let id = "da41d46b-f1ca-4a76-a774-62c269d28731";
    let cursor = "opaque+/=&?% #cursor";
    let path = orders_route(id, Some(cursor)).to_string();

    assert!(path.starts_with(&format!("/conventions/{id}/orders?cursor=")));
    assert_eq!(
        path.parse::<Route>().expect("direct orders route"),
        Route::ConventionOrders {
            id: id.to_owned(),
            query: format!("cursor={cursor}"),
        }
    );
}
