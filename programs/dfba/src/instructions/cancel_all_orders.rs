use crate::instructions::helpers::{
    read_order_queue, require_signer, validate_pda, write_order_queue,
};
use pinocchio::{account_info::AccountInfo, program_error::ProgramError, ProgramResult};

pub(crate) fn process_cancel_all_orders(accounts: &[AccountInfo]) -> ProgramResult {
    let [owner, bid_queue_account, ask_queue_account, ..] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    require_signer(owner)?;
    validate_pda(bid_queue_account, &[b"bid_queue"])?;
    validate_pda(ask_queue_account, &[b"ask_queue"])?;

    let mut bid_queue = read_order_queue(bid_queue_account)?;
    let mut ask_queue = read_order_queue(ask_queue_account)?;
    let owner_key = owner.key();

    bid_queue.orders.retain(|order| &order.owner != owner_key);
    ask_queue.orders.retain(|order| &order.owner != owner_key);

    write_order_queue(bid_queue_account, &bid_queue)?;
    write_order_queue(ask_queue_account, &ask_queue)
}
