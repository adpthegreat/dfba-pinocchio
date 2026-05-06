use crate::state::{AuctionType, Order, OrderType};
use pinocchio::program_error::ProgramError;
use std::vec::Vec;

pub fn execute_auction(
    orders: &mut Vec<Order>,
    auction_type: AuctionType,
) -> Result<(u64, u64), ProgramError> {
    let mut maker_orders = active_order_indices(orders, OrderType::Maker);
    let mut taker_orders = active_order_indices(orders, OrderType::Taker);

    if maker_orders.is_empty() || taker_orders.is_empty() {
        return Ok((0, 0));
    }

    match auction_type {
        AuctionType::Bid => {
            maker_orders.sort_by(|a, b| orders[*b].price.cmp(&orders[*a].price));
            taker_orders.sort_by(|a, b| orders[*a].price.cmp(&orders[*b].price));
        }
        AuctionType::Ask => {
            maker_orders.sort_by(|a, b| orders[*a].price.cmp(&orders[*b].price));
            taker_orders.sort_by(|a, b| orders[*b].price.cmp(&orders[*a].price));
        }
    }

    let mut best_price = 0;
    let mut best_volume = 0;

    let mut all_prices: Vec<u64> = maker_orders.iter().map(|idx| orders[*idx].price).collect();
    all_prices.extend(taker_orders.iter().map(|idx| orders[*idx].price));
    all_prices.sort();
    all_prices.dedup();

    for price in all_prices {
        let volume =
            calculate_volume_at_price(orders, &maker_orders, &taker_orders, price, &auction_type)?;
        if volume > best_volume {
            best_volume = volume;
            best_price = price;
        }
    }

    if best_volume > 0 {
        execute_trades_at_price(
            orders,
            &maker_orders,
            &taker_orders,
            best_price,
            &auction_type,
        )?;
    }

    Ok((best_price, best_volume))
}

fn active_order_indices(orders: &[Order], order_type: OrderType) -> Vec<usize> {
    orders
        .iter()
        .enumerate()
        .filter_map(|(idx, order)| {
            if order.order_type == order_type
                && order.is_active
                && order.filled_quantity < order.quantity
            {
                Some(idx)
            } else {
                None
            }
        })
        .collect()
}

fn calculate_volume_at_price(
    orders: &[Order],
    maker_orders: &[usize],
    taker_orders: &[usize],
    price: u64,
    auction_type: &AuctionType,
) -> Result<u64, ProgramError> {
    let mut maker_volume = 0u64;
    let mut taker_volume = 0u64;

    match auction_type {
        AuctionType::Bid => {
            for idx in maker_orders {
                let order = &orders[*idx];
                if order.price >= price {
                    maker_volume = maker_volume
                        .checked_add(available_quantity(order)?)
                        .ok_or(ProgramError::ArithmeticOverflow)?;
                }
            }

            for idx in taker_orders {
                let order = &orders[*idx];
                if order.price <= price {
                    taker_volume = taker_volume
                        .checked_add(available_quantity(order)?)
                        .ok_or(ProgramError::ArithmeticOverflow)?;
                }
            }
        }
        AuctionType::Ask => {
            for idx in maker_orders {
                let order = &orders[*idx];
                if order.price <= price {
                    maker_volume = maker_volume
                        .checked_add(available_quantity(order)?)
                        .ok_or(ProgramError::ArithmeticOverflow)?;
                }
            }
            for idx in taker_orders {
                let order = &orders[*idx];
                if order.price >= price {
                    taker_volume = taker_volume
                        .checked_add(available_quantity(order)?)
                        .ok_or(ProgramError::ArithmeticOverflow)?;
                }
            }
        }
    }

    Ok(maker_volume.min(taker_volume))
}

fn execute_trades_at_price(
    orders: &mut [Order],
    maker_orders: &[usize],
    taker_orders: &[usize],
    price: u64,
    auction_type: &AuctionType,
) -> Result<(), ProgramError> {
    let total_volume =
        calculate_volume_at_price(orders, maker_orders, taker_orders, price, auction_type)?;
    let mut remaining_volume = total_volume;

    let mut price_groups: Vec<Vec<usize>> = Vec::new();
    let mut current_group: Vec<usize> = Vec::new();
    let mut last_price: Option<u64> = None;

    for idx in taker_orders {
        let order = &orders[*idx];
        let can_fill = match auction_type {
            AuctionType::Bid => order.price <= price,
            AuctionType::Ask => order.price >= price,
        };

        if !can_fill {
            continue;
        }

        if let Some(last_p) = last_price {
            if order.price != last_p && !current_group.is_empty() {
                price_groups.push(current_group.clone());
                current_group.clear();
            }
        }

        current_group.push(*idx);
        last_price = Some(order.price);
    }

    if !current_group.is_empty() {
        price_groups.push(current_group);
    }

    for group in price_groups {
        if remaining_volume == 0 {
            break;
        }

        let mut level_volume = 0u64;
        for idx in &group {
            level_volume = level_volume
                .checked_add(available_quantity(&orders[*idx])?)
                .ok_or(ProgramError::ArithmeticOverflow)?;
        }

        if level_volume == 0 {
            continue;
        }

        let volume_to_fill = level_volume.min(remaining_volume);

        for idx in &group {
            let available = available_quantity(&orders[*idx])?;
            let fill_amount = available
                .checked_mul(volume_to_fill)
                .ok_or(ProgramError::ArithmeticOverflow)?
                / level_volume;
            orders[*idx].filled_quantity = orders[*idx]
                .filled_quantity
                .checked_add(fill_amount)
                .ok_or(ProgramError::ArithmeticOverflow)?;
        }

        remaining_volume = remaining_volume
            .checked_sub(volume_to_fill)
            .ok_or(ProgramError::ArithmeticOverflow)?;
    }

    let mut maker_volume_at_clearing = 0u64;
    for idx in maker_orders {
        let order = &orders[*idx];
        let is_eligible = match auction_type {
            AuctionType::Bid => order.price >= price,
            AuctionType::Ask => order.price <= price,
        };

        if is_eligible {
            maker_volume_at_clearing = maker_volume_at_clearing
                .checked_add(available_quantity(order)?)
                .ok_or(ProgramError::ArithmeticOverflow)?;
        }
    }

    if maker_volume_at_clearing > 0 {
        let maker_fill_volume = total_volume
            .checked_sub(
                total_volume
                    .checked_sub(remaining_volume)
                    .ok_or(ProgramError::ArithmeticOverflow)?,
            )
            .ok_or(ProgramError::ArithmeticOverflow)?;

        for idx in maker_orders {
            let is_eligible = match auction_type {
                AuctionType::Bid => orders[*idx].price >= price,
                AuctionType::Ask => orders[*idx].price <= price,
            };

            if is_eligible {
                let available = available_quantity(&orders[*idx])?;
                let fill_amount = available
                    .checked_mul(maker_fill_volume)
                    .ok_or(ProgramError::ArithmeticOverflow)?
                    / maker_volume_at_clearing;
                orders[*idx].filled_quantity = orders[*idx]
                    .filled_quantity
                    .checked_add(fill_amount)
                    .ok_or(ProgramError::ArithmeticOverflow)?;
            }
        }
    }

    Ok(())
}

fn available_quantity(order: &Order) -> Result<u64, ProgramError> {
    order
        .quantity
        .checked_sub(order.filled_quantity)
        .ok_or(ProgramError::ArithmeticOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AuctionType, Order, OrderType, Side};

    fn make_order(order_type: OrderType, side: Side, price: u64, quantity: u64) -> Order {
        Order {
            id: 0,
            owner: [0u8; 32],
            order_type,
            side,
            price,
            quantity,
            timestamp: 0,
            is_active: true,
            filled_quantity: 0,
        }
    }

    #[test]
    fn test_empty_queues_return_zero() {
        let mut orders = Vec::new();
        let (price, volume) = execute_auction(&mut orders, AuctionType::Bid).unwrap();
        assert_eq!(price, 0);
        assert_eq!(volume, 0);
    }

    #[test]
    fn test_bid_auction_matches_maker_taker() {
        let mut orders = vec![
            make_order(OrderType::Maker, Side::Buy, 100, 10),
            make_order(OrderType::Taker, Side::Sell, 90, 5),
        ];
        let (price, volume) = execute_auction(&mut orders, AuctionType::Bid).unwrap();
        assert!(volume > 0, "expected a fill");
        assert!(price >= 90 && price <= 100);
    }

    #[test]
    fn test_no_cross_means_zero_volume() {
        // Maker bids 80, Taker asks 100 — no cross.
        let mut orders = vec![
            make_order(OrderType::Maker, Side::Buy, 80, 10),
            make_order(OrderType::Taker, Side::Sell, 100, 10),
        ];
        let (_, volume) = execute_auction(&mut orders, AuctionType::Bid).unwrap();
        assert_eq!(volume, 0);
    }

    #[test]
    fn test_ask_auction_matches() {
        let mut orders = vec![
            make_order(OrderType::Maker, Side::Sell, 90, 10),
            make_order(OrderType::Taker, Side::Buy, 100, 10),
        ];
        let (price, volume) = execute_auction(&mut orders, AuctionType::Ask).unwrap();
        assert!(volume > 0);
        assert!(price >= 90 && price <= 100);
    }

    #[test]
    fn test_partial_fill_respects_quantity() {
        let mut orders = vec![
            make_order(OrderType::Maker, Side::Buy, 100, 20),
            make_order(OrderType::Taker, Side::Sell, 95, 5),
        ];
        let (_, volume) = execute_auction(&mut orders, AuctionType::Bid).unwrap();
        assert_eq!(volume, 5, "limited by taker quantity");
    }
}
