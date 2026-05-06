use crate::instructions::helpers::{
    parse_place_order_params_vec, place_order as append_order, read_auction_state,
    read_order_queue, require_not_paused, require_signer, require_system_program,
    validate_order_params, validate_pda, write_order_queue,
};
use pinocchio::{
    account_info::AccountInfo,
    program_error::ProgramError,
    sysvars::{clock::Clock, Sysvar},
    ProgramResult,
};

pub(crate) fn process_cancel_all_and_post_new_orders(
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    let [order_placer, auction_state_account, bid_queue_account, ask_queue_account, system_program, ..] =
        accounts
    else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    require_signer(order_placer)?;
    require_system_program(system_program)?;
    validate_pda(auction_state_account, &[b"auction_state"])?;
    validate_pda(bid_queue_account, &[b"bid_queue"])?;
    validate_pda(ask_queue_account, &[b"ask_queue"])?;

    let orders = parse_place_order_params_vec(data)?;
    let auction_state = read_auction_state(auction_state_account)?;
    require_not_paused(&auction_state)?;

    let mut bid_queue = read_order_queue(bid_queue_account)?;
    let mut ask_queue = read_order_queue(ask_queue_account)?;
    let owner = order_placer.key();

    bid_queue.orders.retain(|order| &order.owner != owner);
    ask_queue.orders.retain(|order| &order.owner != owner);

    for params in orders {
        validate_order_params(&params)?;
        let timestamp = Clock::get()?.unix_timestamp;
        append_order(&mut bid_queue, &mut ask_queue, owner, params, timestamp)?;
    }

    write_order_queue(bid_queue_account, &bid_queue)?;
    write_order_queue(ask_queue_account, &ask_queue)
}
